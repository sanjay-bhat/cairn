# Journal

A running record of what was done and why, newest last, written as the work happens. The
decision records (`docs/decisions/`) say what was decided; this says how it got there:
what was tried, what failed, and what changed the plan. The history pages on the site are
written from it.

Each entry: the date, what was being attempted, what happened, and what was decided.

## 2026-12-02: the fuzzer is run at full size, and doesn't come back clean

- **Attempt.** After M8 merged (0.0.32), the fuzzer was run at 60,000 programs a seed, eight
  seeds a round, to get it clean enough to run every day.
- **What happened.** Four rounds of fixing what each found: 9 kinds of break, then about
  15, then 6, then 3. Each fix made the checker and the builder agree on one more shape of
  program; the next round found another shape. Two further rounds tried to make a `todo()`
  or `panic` inside a tuple, an argument or a pattern stop the code around it by changing
  the value's type to `never`. They fixed some programs and broke others (names declared
  beside the value lost their types), and went from 4 of 8 clean seeds to 0 of 8.
- **Decided.** Stop patching. Keep rounds five and six on a side branch
  (`fuzz-rounds-5-6`), ship the four converging rounds (pull request 29, 0.0.33), leave
  the daily timer off, and design the fix properly.
- **Also found.** An internal compiler error that was already on `main`: `Total<int>()`
  on a method that takes no type arguments. Fixed in the same pull request.

## 2026-12-02: why patching didn't converge, and the design chosen

- **The cause.** The compiler answered two questions in two places, with rules written
  separately: "does this code stop before producing a value?" and "is every type fully
  known?". The checker used about 43 special-case calls; the builder worked both out
  again from the shape of the code. Every disagreement was a program that checks and then
  doesn't build.
- **Options put to the maintainer.** (A) keep patching; (B) the checker decides both, once,
  and the builder reads the answer; (C) refuse any `todo()` whose type isn't written.
- **Decided: B.** C is simpler but breaks "a hole fits anywhere", which is what lets an
  agent outline a program top-down (decision 0031).

## 2026-12-02 and 03: building option B

- **First attempt: give an untyped `todo()` the type `never`.** Six corpus programs broke at
  once, with messages like "can't apply `+` to `never` and `int`". The checker lets an
  unknown type pass in more than forty places, and `never` would have had to be taught to
  each of them: the same patch-by-patch work as before, in a new spot.
- **Changed course: "never finishes" is a mark, not a type.** An untyped hole keeps the
  unknown type every check already lets pass, and is marked as never finishing. The mark
  spreads by one rule (an expression never finishes if a part of it that always runs
  never finishes, or every way through it ends so), and to names: `let x = todo();`
  makes every read of `x` never finish.
- **The mark is worked out in one pass after checking** (`check/settle.rs`), not while
  checking, because a function can read a top-level name declared below it. The builder's
  own two functions for the question (`bare_never`, `cut_short`) now just read the mark.
- **Result of the mark alone** (round on seeds 301 to 308, before the second half existed):
  4 of 8 seeds clean and two kinds of break left, both about names: a top-level tuple
  declared from a value that never arrives, and the variable of a `for` declared from
  one. Both fixed by the same rule (reading such a name never finishes) in the builder.
- **Second half: open types are reported once, at the end of checking.** A pass walks
  every value the program would make, gives each what the code around it says (the other
  branch, the list's item type, the parameter, the other side of `==`), and reports what
  is still open. Seven of about 190 valid programs tripped the first version, for three
  reasons, each a real rule the pass was missing: a part from a later phase's module, an
  argument whose type the call settles afterwards, and code after a top-level statement
  that never finishes. With those three rules the sweep is clean.
- **It runs only when there are no other errors.** An open type is often the result of
  another mistake, and the existing corpus of error messages stayed exactly as it was.
- **Not built, and said so**: refusing a type argument worked out to be `never`. It is
  listed as open in decision 0035.
- **Round with both halves (seeds 401 to 408): 6 of 8 clean**, the best so far, with two
  single breaks. Neither was about holes. One was a record whose field had the name of
  a method its interface has (the checker and the builder each picked a different
  `Hello`): now an error, C0229. The other was an open type excused by mistake, because
  a lambda's untyped parameter looked like a value from a later phase's module.
- **The four shapes left over from the patching rounds** were fixed in the same pass, as
  ordinary errors: assigning to a name that isn't a variable (`None = None;`), `match`
  on `void`, and the builder now names the real reason for `text[0][1] = x` (indexing a
  string, a known gap).
- **Next round (seeds 501 to 508, plus the two that had failed): 9 of 10 clean.** The one
  break came from a regression program added an hour earlier: the fuzzer changed it
  into a call of a name whose value never arrived (`first("x")`), which nothing had
  covered. Fixed: calling such a name never finishes.
- **An independent reviewer** (a fresh agent, told only what the change claims) was set
  to break it while a confirmation round ran.

## 2026-12-03: the independent review finds the first version wrong in both directions

- **What it found.** In about 230 probe programs, compared against the compiler on
  `main`: two programs that now built and then stopped wrongly (a call that returns
  normally was marked as never finishing, because the type of its result mentioned
  `never`); generic code made for `never` that no longer built; fourteen ordinary programs
  the new pass refused, such as `Assert.Equal([], xs)` and
  `let ws: List<int> = xs.Fold([], ...)`; four shapes where the builder still ended a
  block by its own rule; `a++` on a name that never arrived; and the spec's own new
  example (`[1, panic("x"), 3]`) rejected.
- **Fixed, each with a program in the corpus.** Only the type `never` itself ends code. The
  builder also asks the type its copy of generic code gives. A block ends where the mark
  says. The checker now notes what every place wants as it goes, and the pass reads
  that, instead of the pass guessing from the shape of the code. A list item that never
  arrives says nothing about what the list holds.
- **A decision the review forced.** `Try(false, () => panic("boom"))` makes `T` "a value
  that never arrives". Some such programs built on `main` and others failed in the
  builder with a misleading message. Refused now, at the call, with the fix in the
  message (`Try<int>(...)`): one rule in place of "sometimes".
- **A bug in the fix itself, found by re-running the review's programs.** Names declared at
  the top level were linked to their `let` by counting declarations made while checking
  it, and top-level names are declared earlier. The link is by the names written in the
  pattern now.
- **Meanwhile the fuzzer kept finding bugs that have nothing to do with holes**: arguments
  to `List<float>(2)`, `Stack.Count<int>()` on a class with no such method, a generic bound
  that isn't an interface, a field with the name of a method its interface has. Each is
  fixed. The lesson recorded: the redesign ended one family of bugs; the fuzzer's job is
  the others, one at a time, and that work doesn't end at a date.

## 2026-12-03: a fix for the review breaks every seed, and then two clean rounds

- **0 of 9.** One of the review's fourteen over-rejections was a built-in method whose
  result type is settled by what the result is wanted as (`let ws: List<int> =
  xs.Fold([], ...)`). The fix settled the type and forgot to check the arguments again
  against it, so a wrong argument passed the checker and failed in the builder. Every
  seed of the next round found it. Fixed: the arguments are checked again once the type
  is settled (`errors/C0204-settled-later`). The lesson recorded: a fix that makes the
  checker accept more is exactly what the fuzzer is for, and it gets a full round before
  anything else is built on it.
- **9 of 9, then 8 of 8.** Seeds 607, 701, 702, 707, 801 to 805, then the new seeds 901
  to 908: about 956,000 changed programs, no break. The first fully clean rounds at
  this size.
- **Decision: the fuzzer goes back on its daily timer.** Decision 0035 said it would
  once several rounds in a row were clean. It was taken off because a workflow that is
  red most mornings gets ignored; that reason no longer holds. A clean round is not a
  proof, and the documents say so.
- **Left open, written in decision 0035:** a generic function of the program's own takes
  nothing from the type its result is wanted as; `let x = [];` still complains in code
  that never runs; whether decision 0031's three "write the type" places are still needed.

## 2026-12-03: the newcomer's history and the site get a sense of humour

- **Asked for by the maintainer:** sarcasm, idioms and a mad-scientist voice in the
  newcomer's history, on the website and wherever else it fits. "Make it fun."
- **Where it went.** `docs/history/newbie.md` throughout; a line at the end of each
  chapter of the story; a sentence here and there on the home page, the history page
  and the benchmarks page.
- **Where it did not go, on purpose.** Compiler messages, the spec, the decision records,
  the expert history and the guides for agents stay plain: tools and models read them,
  and a joke in an error message is a bug. The words in the story's `says` fields are the
  records' own and are not touched. The line of decision 0032 is unchanged.
- **Rules kept.** Every fact, number and code sample is as it was. Nothing is quoted from
  any show or film: the voice is the project's own.

## 2026-12-03: an independent security review, and what it found

- **Asked for by the maintainer:** look for what a hostile input could do, and add
  safeguards. A fresh agent with no context reviewed the compiler, both servers, the
  generated code, the site and the workflows. It read; it changed nothing.
- **What it found sound.** No way for a Cairn program to leave its sandbox; the buffer
  code and the one `unsafe` block; the history search; no secret in any commit; no way for
  a pull request from a fork to reach a secret.
- **What it found broken, each confirmed by running it.** A long run of `?` in a type
  overflowed the stack and took the language server with it (the panic net can't catch
  an abort). Thirty lines of `let b = (a, a);` doubled a type until memory ran out. A
  generic function calling itself with `(T, T)` made `cairn build` run for ever: the
  guard counted how deep a type was, and a tuple grows wide. The agent server read `.crn`
  files anywhere on disk, and neither server limited what it would read.
- **Fixed.** At most 8 `?` on a type (C0116). A type of more than 10,000 parts is an
  error at the expression (C0118). The builder's guard counts size as well as depth. A
  source file over 2 MB is refused before it is parsed (C0119, new). `cairn mcp` reads
  files and runs tests only under the folder it was started in, forgets files past 64,
  and skips a line over 16 MB; `cairn lsp` no longer takes a body's memory on a header's word (the header lines
  themselves were still unbounded: see the re-review entry).
- **Decided: limits are errors with numbers in them.** Each limit is far above any real
  program and says its number in the message, so an agent that hits one knows what to
  change.

## 2026-12-03: the rest of the security review: the pipeline, the site, and three corrections

- **Release pipeline.** The release workflow gave every job a token that could publish,
  and ran unpinned tools from PyPI beside it. Now only the last job can write, and it
  runs nothing but GitHub's own actions; the Python tools and Binaryen are pinned by checksum (the Rust toolchain and the
  site's publishing tool were not: see the re-review entry); each release
  carries `SHA256SUMS` and a signed statement of where it was built. Actions are pinned to
  commits. The site's Cloudflare secrets moved to a job that only publishes.
- **The site.** It sent no Content-Security-Policy. **Attempt considered and dropped:**
  moving every inline script into a file, as the History pages do; the home page's
  scripts are filled in by the build, and that is a large change for no more safety.
  **Chosen:** the build hashes each inline script it wrote and the policy names those
  hashes, so anything injected later has no hash and doesn't run. Checked in a browser:
  every page clean, an injected script and a request to another host refused. Fonts are
  served from the site now, which also stops reporting each visitor to a font host.
- **A claim that was wrong.** The README and the newcomer's history said the compiler
  checks `uses` today. It doesn't: the reviewer ran a function without `uses` calling one
  with it, and it passed. Corrected everywhere, and `SECURITY.md` now says what protects
  a user today (the loader offers only printing) and what doesn't yet.
- **Not fixed, on purpose: the predictable hash in `Map` and `Set`.** Seeding only the
  string hash would look like a fix and not be one: integer and tuple keys collide
  whatever the seed, because their hashes are combined before any seed could mix in. It
  needs seeded hashing at every leaf, measured against the benchmarks. No Cairn program
  takes keys from a stranger until Phase 4's server hosts, so it is on the roadmap there.
- **Not fixed, on purpose: `uses` checking.** It is Phase 5 work. What the review changed
  is the order: the compile-time rule has to arrive no later than the first host
  function that does I/O. Written into the roadmap.
- **Also left:** `cargo deny` in CI (the advisories are already watched by Dependabot),
  and a watchdog thread around each server request (the limits above removed the ways to hang known at
  the time, and the re-review found six more; the fuzzer should look for others before a
  watchdog hides them).

## 2026-12-03: encryption is decided before it can be built

- **Asked for by the maintainer:** "the best encryption and decryption package as a
  feature of this language".
- **Decided (0036):** the platform's Web Crypto behind `Std.Crypto`. Not written in Cairn:
  WebAssembly can't promise constant time. Not a bundled library, except later for
  Argon2id. The maintainer chose this from the three the security review compared.
- **What "best" turned out to mean.** Not the most algorithms. An API with no nonce to
  pass, no mode to name, keys that can't be printed and decryption that never returns
  half an answer, because the author is often a model that has read the wrong examples.
- **Checked before writing it down.** Ed25519 and X25519 are in all three browser engines
  and Node today; post-quantum key exchange is a draft behind flags. So v0.1 ships
  without it, and the sealed format carries a version byte so it can arrive later.
- **Nothing is built.** It needs `async` (Phase 4) and `Secret<T>` (Phase 5). The record,
  the spec's runtime chapter and the roadmap say when.

## 2026-12-03: open-weight models go on the roadmap, and porting one does not

- **Asked by the maintainer:** is there merit in porting an open-weight model (Qwen,
  DeepSeek and the like) to Cairn?
- **Answered: not the model.** Running one is matrix arithmetic on a GPU, Cairn has no
  GPU until Phase 11, mature engines exist, and decision 0001 already says Cairn doesn't
  compete on numeric ML. A port would be slower and would show nothing Cairn is for.
- **Decided: four places they do belong.** In the M9 benchmark beside the paid models
  (cheap, and anyone can repeat the run). As a local provider in Phase 6, through the
  OpenAI-compatible adapter. After v0.1, a coding model tuned on Cairn itself, because a
  new language has no training data and only open weights can be given some. And in
  Phase 11, a small transformer in Cairn on WebGPU as a showcase.
- **Not started.** These are lines on the roadmap; M9 is still waiting for the word.

## 2026-12-03: eight things to build with Cairn go on the roadmap

- **Asked by the maintainer:** what else can be done with Cairn? All eight ideas offered
  were accepted.
- **The test each had to pass:** does it use what only Cairn has (a sandbox, permissions in
  the code, a module of a few kilobytes, a compiler made for agents)? Anything that would
  compete on raw speed or on an existing ecosystem was left out: systems programming,
  data science, game engines.
- **Added.** Phase 4: a GitHub Action for `cairn check`, an edge-function template, a
  worked example of rules shared by browser and server. After Phase 5: Cairn as the
  scripting layer inside another product. After Phase 7: code mode (a model writes a
  program that calls its tools, run in a sandbox), which sharpens the prototype decision
  0033 already listed; and evals in CI as an Action. Phase 8: tool servers published
  with their permissions in the lockfile, and a beginners' course in the playground.
- **Nothing started, and no phase reordered.** Two of these sharpen lines that were
  already there (code mode, tool servers) and six are new.

## 2026-12-03: the re-review of the security fixes finds six more ways to stall the compiler

- **Attempt.** A second fresh agent was given the security fixes and told to break them.
  The first fixes held (pinned actions, checksums, the site's policy in a real browser,
  the `?` limit, the path check on a named file). It found more.
- **What happened: the parser read some text twice at every level.** A statement starting
  with `if` or `{` was parsed as a block and, when it turned out to be an expression
  (`if (c) { .. } else 1;`), parsed again; an attribute's arguments were parsed once to
  see whether an item followed and again for real. Thirty levels is 2³⁰ readings: a file
  of 500 bytes took from eight seconds to for ever, in `check`, `fmt`, the editor, the
  agent server and the playground. **Fixed** by keeping the first reading and handing it
  to the expression parser, and by remembering the answer for each `[`. **Added as a
  net:** the parser counts the tokens it reads and stops at 64 for each token in the file
  plus two million (C0116), which also ends `a<a<a<...`, quadratic before.
- **Dead end.** The first budget was 64 readings a token plus 4,096. Five hundred nested
  brackets, which are allowed, went over it: every `(` is looked ahead through to see
  whether it starts a lambda, so brackets cost their depth. Hence the two million.
- **What happened: a generic function that never stops copying.** `Grow<(T, int)>` and
  `Grow<(int, T)>` from inside `Grow<T>` keep every type small and double the copies at
  each level; the limits on a type's depth and size never saw it and `build` never
  ended. **Fixed:** at most 5,000 copies of generic code in a program (C0301). 20,000
  was tried first and took six seconds to reach.
- **What happened: the agent server read a file outside its folder after all.** `test` on
  a folder skipped linked folders but followed a linked file, so a link called
  `notes.crn` to anything readable had its text quoted back in the errors. **Fixed:** a
  linked file is taken only if it resolves inside the folder that was named. Also:
  `cairn mcp --root <folder>` names the folder, and the server warns when it is a home
  folder or a whole disk; `text` over 2 MB is refused; a line exactly one byte over the
  16 MB limit no longer takes the next message with it.
- **What happened: printing errors cost errors times line length.** 40,000 errors on one
  line was 9 GB of text. **Fixed:** a file reports its first 200 diagnostics and counts
  the rest (C0120, new), and a line over 400 bytes is shown as the 80 characters either
  side of the error.
- **What happened: types and matches just under their limits.** A type of 8,191 parts
  used 800 times, and a `match` on a tuple of n values whose arms each name one (2ⁿ
  combinations to rule out). **Fixed:** a type may have 1,000 parts (was 10,000), a
  file's large types 1,000,000 between them, and checking a file's patterns has a budget
  of work (all C0118). **Dead end:** the first match budget, a million rows looked at,
  refused the corpus's own 1,000-arm `match` on `Some(n)`, which is slow but honest; it
  is four million now, about two seconds at worst. A generated `match` of a few thousand
  nested literals would still be refused: the real fix is a faster algorithm, not a
  larger number.
- **Smaller.** `cairn lsp` bounds header lines (8 KB) and reads and drops a body over
  16 MB, answering with an error, where it used to die. `await x ? ? ?...` and
  `new new new...` now meet the limits other chains meet. A string literal with a piece
  of text over 64 KB is an error (C0116) and no longer an internal error at build time.
  `cairn fmt` refuses a file over 2 MB instead of calling it formatted. The playground
  forgets a text it was stopped on as soon as the text changes.
- **The workflows.** The site's publishing tool is now installed from a lockfile
  (`.github/deploy/`), with no install scripts and no secret in that step; the token is
  given only to the step that publishes, and the job sets up Node first (the tool needs
  22 or later). **Not done, on purpose:** the Rust toolchain is still `stable` rather
  than an exact version, and Dependabot doesn't watch the hashed Python pins; both are
  bumped by hand.
- **Decision 0036 corrected before it reaches `main`.** HMAC and HKDF are keyed and move
  to Phase 5. `SealTo` is HPKE (RFC 9180) and doesn't say who sent a message. Nonces and
  keys never come from the replayed `Random` stream. `Crypto.Equal` says how it is
  constant-time. The version byte is authenticated. AES-GCM doesn't commit to its key,
  `SealTo` data can be recorded now and read by a quantum computer later, and PBKDF2's
  count is limited by the strictest host. "Can promise constant time" became "is written
  to".
- **Claims corrected.** The README said most errors carry a fix (19 of 53 do) and that
  `uses` gives a one-line answer today (nothing checks it until Phase 5). The spec said
  every host has Web Crypto's algorithms; that isn't confirmed for all five.
- **Left open.** `cairn test` on a file within a few bytes of 2 MB wasn't looked at
  again. No per-request watchdog in the servers yet: the limits are the defence.

## 2026-12-03: the harness for milestone 9

- **Asked by the maintainer:** start M9, on a budget of $20, open-weight models first and
  Claude through their Claude Max plan after; no GPT for now.
- **Built.** `scripts/bench-models.mjs`: a model gets a primer (the spec's chapters on
  syntax and types) and a task, answers with a file, and the harness adds hidden tests and
  runs `cairn test`. Four answers in all, with the compiler's errors or the failing tests
  told back after each. Two conditions, `plain` and `mcp`; in `mcp` the harness is itself
  an MCP client of `cairn mcp --root` on an empty folder. Adapters for any OpenAI-style
  chat API (OpenRouter, and the open-weight models' own providers), for Claude Code, and
  two offline stand-ins.
- **Decided: money can't run away.** A model with a price runs only with `--max-dollars`,
  and the harness stops before a request whose worst case (its input plus 16,000 tokens
  out) could pass it. A model with no checked price isn't run. Keys stay in environment
  variables; a test checks the key reaches the server and appears nowhere else.
- **Decided: `test` is not one of the tools.** It runs files on disk and the model writes
  none; the other seven `cairn mcp` tools are offered.
- **Dead end, and a good sign for the benchmark.** Writing the three sample tasks, three
  mistakes in Cairn got past the author (an agent with this whole repository open):
  `UnwrapOr` (Cairn has `??`), a guard written `if` (it is `when`), and `IsErr` (Cairn
  has `is Err(_)`). The compiler caught all three. This is exactly what M9 measures.
- **What happened: the first test run found a real bug.** `cairn check` writes its errors
  to standard error, and the harness read standard output only, so a model in `plain`
  would have been told "your code doesn't compile" with no errors. The offline stand-in
  now refuses feedback that doesn't show the error itself.
- **Not done yet.** The real task set (three samples so far); the Claude Code adapter
  has not run, because the `claude` command isn't installed here; prices and model ids
  are left blank until they are checked on the providers' pages.

## 2026-12-03: thirty tasks for milestone 9, and a review that broke the judge

- **Built.** 30 tasks (10 easy, 14 medium, 6 hard) covering lists, strings, maps, sets,
  deques, tuples, records and `with`, classes, enums, interfaces, generics with and
  without bounds, closures, `Option`, `Result`, recursion and parsing. Each has a
  statement, a reference solution, hidden tests and `meta.json`. Every feature used was
  probed first; every reference passes (`--validate`, now in CI).
- **What happened: two harness bugs, found by its own tests before any money was spent.**
  `cairn test` skips a file that uses something only a later phase builds and reports no
  failures, and the harness read that as a pass. And a model writing its own tests
  would have thrown the count off. **Fixed:** a pass is every hidden test, by name, run
  and passed; a skipped file is its own outcome, `needs-later-phase`.
- **An independent review broke the judge.** A model that declared its own `Assert`
  (`class Assert` with do-nothing `Equal` and `True`) passed every task. **Fixed twice
  over:** the harness refuses an answer that declares `Assert`, `Math` or `Console`
  (read from the compiler's outline, which also catches `let Assert = ...`), and two
  canary tests, added after the hidden ones, must fail with the real `Assert`'s
  message. A doc comment's example, which `cairn test` runs as a test, could also have
  replaced a hidden test of the same name; now every test of a hidden name must pass.
- **The review also found tests too weak to fail plausible wrong answers** (026 sorted
  depth first, 027 not refreshing a replaced key or evicting before checking, 030
  accepting `VV`, 007 stripping punctuation, 014 refusing to withdraw everything), each
  shown with a solution that passed. Each now has a test that fails it. Two statements
  were tightened (003: digits only; 016: an untestable tie rule removed), and three
  difficulty labels moved as measured (011 easy, 012 hard, 027 medium).
- **The primer was wrong in one place:** chapter 1 still said "Nothing here compiles
  yet". Corrected, and chapter 2 now says strings have `Length` and `IsEmpty` and that a
  character is `s.Slice(i..i + 1)`, which the compiler already accepted.
- **Found, not fixed: a gap models will fall into.** `cairn check` accepts
  `foreach (c in text)`, `text[i]` and `grid[r][c]` on strings, and `cairn build`
  refuses them (C0301, with a note naming Phase 2, which is over). Models reach for
  these first. The benchmark reports such attempts in their own column; whether the
  language should build them or the checker refuse them is a decision for the
  maintainer, and the benchmark's numbers will say how much it matters.
- **What happened: the editors' grammar couldn't read a match guard that is a single
  name.** `Some(n) when digits => ...` was read as a lambda, `digits => ...`, because the
  grammar always preferred that reading; the compiler has a flag for it (`in_guard`) and
  tree-sitter can't. Found because the editor tests parse every program in the
  repository, and a task's reference solution used one. **Fixed:** a name before `=>` is
  now read both ways and the reading that fails is dropped; lambdas still parse as before.
- **Dead end.** My own expected answer for one maze was wrong (it was walled off), and so
  was one new palindrome test; Python and the compiler agreed against me both times.

## 2026-12-03: after Phase 3, a living leaderboard

- **Asked by the maintainer:** what from OpenRouter could adopt into Cairn, and which of it
  would be a multiplier?
- **Offered:** fallback models, routing by what a call needs (which the compiler knows),
  a data-retention policy checked against `Secret<T>`, and cost on every answer, all for
  Phase 6; and an OpenAI-compatible adapter as the answer to the open question of v0.1's
  providers. Not adopted yet: they wait for a decision record.
- **Decided: the multiplier is one key for every model.** After Phase 3 the M9 benchmark
  becomes a living leaderboard, rerun on each notable model release through OpenRouter:
  a few dollars for an open-weight model, a smaller sample for the most expensive unless
  a run is sponsored. Added to the roadmap after Phase 3.

## 2026-12-03: four ideas from Zig go on the roadmap

- **Asked by the maintainer:** what can Cairn adopt from Zig? All four ideas offered were
  accepted.
- **Added.** Error return traces in Phase 5: in tests and debug builds an `Err` carries
  the `?` sites it passed through, so an agent reads where an error began instead of
  guessing. Dependencies pinned by a hash of their contents in Phase 8, beside the
  permissions the lockfile already records. Compile-time evaluation of pure functions
  (no `uses`) with constant arguments, after v0.1, with no new syntax. And a `cairn test`
  check for `Bytes` and `Buffer` memory a test leaves allocated, in Phase 4 or sooner.
- **Turned down, with reasons.** Allocators passed by hand (Cairn is garbage-collected);
  `comptime` as the way to write generics (powerful, and hard for models to get right);
  build scripts written in the language (code that runs on every machine that builds the
  project, a supply-chain risk); release modes without safety checks.
- **Already in Cairn from Zig's book:** tests beside the code, one formatter, and Zig's
  cross-compiler in the release workflow. Each new idea still needs a decision record
  before it is built.

## 2026-12-03: six ideas from Rust go on the roadmap

- **Asked by the maintainer:** what can Cairn adopt from Rust? All six ideas offered were
  accepted, and the first was to be done at once.
- **What happened: a hole found while answering.** `F();`, where `F` returns a `Result`,
  compiled without a word: in a language with no exceptions, the easiest way to lose a
  failure. Rust warns (`#[must_use]`). The warning is being added now, on its own branch.
- **Added.** `cairn fix` applying only the fixes marked certain (Phase 4); enums that may
  gain cases, for the AI library's error types (Phase 6); editions and a check that a
  release doesn't break its API without a new major version (Phase 8); every published
  package built with each new compiler before it ships (after v0.1).
- **Turned down, with reasons.** Ownership, borrowing and lifetimes (Cairn chose a
  garbage collector so that models and newcomers don't fight a borrow checker); macros
  (hard for models to read and write); Cargo's feature flags (a build for every
  combination); two string types.

## 2026-12-03: an unused Result is a warning (decision 0037)

- **Found** while listing what Cairn could take from Rust: `Save(note);`, where `Save`
  returns a `Result`, compiled without a word, and any error in it was lost.
- **Decided: a warning, C0238, for `Result` only.** Not an error: a deliberate drop
  shouldn't fail a build, and the warning already stops an agent that reads `cairn
  check`. Not for `Option`: dropping one is routine (`list.RemoveLast();`), and a warning
  people learn to ignore is worse than none. The fix, `?`, is offered only where it
  compiles as it stands; `let _ = ...;` is the way to drop one on purpose.
- **What happened.** Only one program in the repository was affected, a corpus program
  for C0234 whose `Err("lost");` already had an error; a `Result` of unknown type now
  gets no second message. Built on its own branch from `main`, apart from milestone 9.
- **Left.** A `Result` returned by a lambda whose value is dropped
  (`items.ForEach(x => Save(x))`).

## 2026-12-03: Cairn can ask to speak to the manager

- **Asked by the maintainer:** a "manager" Cairn can call when it can't get its way, after
  the customer who demands one, with ideas from the stories people tell about them.
- **Decided, onto the roadmap:** `uses Manager` (Phase 5). Code escalates what it may not
  decide itself to a chain the host names in `cairn.toml` (a stronger model, then a
  person): `Manager.Approve` for something outside its grants, answered `Approved`,
  `Denied(reason)` or `Countered(offer)`; `Manager.Extend` for more budget. Sending a
  failed answer back to a stronger model (Phase 6). Every call kept as a ticket that can
  become an eval case (Phase 7). A `manager` tool in `cairn mcp` for a coding agent stuck
  on the same error (Phase 4 or sooner).
- **The serious part.** Most of those stories end with the manager backing the staff. So
  here: a denial is final for the run, a program can't approve itself, a model can't act
  as the manager, and text in a prompt claiming approval counts for nothing. That is the
  defence against prompt injection.
- **Not designed yet.** It needs a decision record (names, the `cairn.toml` shape, how a
  person is reached, what a ticket holds) before Phase 5.

## 2026-12-03: two checkouts shared one compiled grammar

- **What happened.** A push was stopped by the editors' test: the grammar couldn't parse a
  match guard, the bug fixed earlier the same day. The fix was there; the parser wasn't.
  The tree-sitter tool caches the compiled grammar by its name alone, and a worktree of
  `main` (made to build decision 0037 apart from milestone 9) had compiled `main`'s older
  grammar into the shared cache, which this checkout then used.
- **Fixed** in the test: it now gives the tool a cache of its own for each run, so two
  checkouts can't run each other's parser. A push over SSH also kept failing while the
  four-minute pre-push check ran (the connection was dropped while it waited); pushing
  over HTTPS, which connects again after the check, works.

## 2026-12-03: picking the open-weight models, and paying for them

- **Attempt.** Fill in the four open-weight models for milestone 9 (DeepSeek, Qwen, Kimi,
  GLM) from OpenRouter's own catalog, rather than from memory: its list of models, and
  for each model the list of hosts that serve it.
- **What happened.** One model id is many hosts at different prices: DeepSeek V4 Pro
  from $0.12 to $1.98 per million tokens in, depending on who serves it, and the
  cheapest hosts say they run 4-bit copies, which can write worse code. DeepSeek's own
  endpoint charges double at busy hours. The benchmark sites disagree on which open
  model codes best (one ranks GLM first, another Reflection AI's Beam 1.0, an American
  open-weight model the original four didn't include). Some reasoning models want their
  thinking sent back with a tool call, or refuse the next request.
- **Decided.** The strongest of each family, each sent to its maker's own endpoint with
  no fallback (`route` in models.json, OpenRouter's `provider` field): DeepSeek V4 Pro
  0813, Qwen3.8 2.4T, Kimi K3.1 Pro, GLM-5.4. Beam 1.0 added as a fifth, cheap and not
  Chinese, on Together (its maker doesn't serve it). The price written down is the
  highest the host charges, so the budget never under-counts; the results record what
  OpenRouter says each request cost. Thinking goes back with tool calls. The key stays
  in the macOS Keychain, read by the run command, never in a file.
- **The money doesn't fit yet.** A rough guess for all five on 30 tasks in both
  conditions is $24 to $42, against a $10 key. A pilot of two tasks (about $2, and its
  attempts count toward the full run) measures the real cost; then the full run is cut
  to fit, by models or by tasks.

## 2026-12-03: the first paid trial of milestone 9

- **Attempt.** One request to each of the five models on the easiest task, then a trial
  of two tasks (balanced brackets, medium; build order, hard), with and without the
  compiler's tools, each model capped, $2 in all.
- **What happened.** Four of the five answered the first request; DeepSeek's own endpoint
  was refused by the account's setting against hosts that may train on what they're
  sent. The setting stayed on and DeepSeek went to Alibaba Cloud, which charges the same
  or less. In the trial, 18 of 20 attempts passed on the first answer. The other two were
  the harness's fault: Beam's host refused a second round because an earlier answer came
  back without its thinking (the harness sent thinking back only with tool calls), and
  one Qwen answer took longer than the ten minutes the harness waited.
- **What the bill showed.** The harness first counted every request at the listed price,
  three times what OpenRouter charged: OpenRouter says what a request cost only when
  asked. Asked, it does. Its meter still came out about $0.12 above the harness's count:
  the Qwen answer the harness gave up on was finished, and charged for, after it left.
- **Fixed.** Thinking goes back with every answer. A request may take 30 minutes. An
  answer that never arrives isn't sent again, and counts against the budget at the most
  it could have cost. An attempt that ended in an error is tried again on a rerun, and
  what it spent still counts. Results record the commit they started from.
- **Measured cost.** About $0.005 an attempt for Beam, $0.01 for DeepSeek, $0.02 for
  Kimi, $0.04 to $0.06 for Qwen and GLM (one GLM attempt made 11 tool calls and cost
  $0.12). All five on the other 28 tasks should come to $6 to $8.

## 2026-12-03: the full run, a lying max_tokens, and the results page

- **What happened.** All five models through all thirty tasks, both ways: 375 answers
  judged by the time the page was first drawn, 99% right the first time. On the hard
  tasks Qwen thought for up to 56,663 tokens in one answer, though the request allowed
  16,000: Alibaba didn't hold it to the limit, so the budget's worst case was wrong. A
  rerun of ten tasks on Beam with its answers kept passed only six first time, against
  ten of ten in the run before; reading the answers, the passes were real Cairn, and the
  misses were C# habits (`long` mixed with `int`, an untyped `[]`, `pair.0`).
- **Decided.** The worst case for a request is now the longest answer a model has given,
  when that is longer than the limit; an attempt the budget stops partway is kept with
  what it spent. Every round now keeps its answer, so a pass can be read later. Beam and
  DeepSeek were asked a second time to see how far first-try rates move.
- **The page.** `/bench/models/`, drawn by `scripts/models_site.py` from the newest run in
  `bench/models/results/`: the rates both ways, the cost of a right answer, run against
  run, by difficulty, and every error code a failed answer hit. Its verdict is written
  from the numbers: with nearly everything passing, it says the tasks were what got
  measured, and that harder ones come next. The page's two scripts are the speed page's,
  character for character, so the Content-Security-Policy gained no hashes.

## 2026-12-03: four errors that now say what to write

- **Why.** The benchmark's failed answers were C# and Rust habits, met with errors that
  named the symptom: `(long)nums[i]` got "expected `)`, found `nums`", `pair.0` got
  "expected a name, found `0`", `shape?.Label` (a method without its call) got "expected
  `string?`, found `Func<string>?`", and `big < limit` got "can't order `long` and `int`"
  with nothing to do about it.
- **Done.** C0117, a C# cast, with a fix to `long(x)` for a number type and a pointer to
  patterns for any other; C0121, a tuple part by number, saying to take the tuple apart;
  C0204 now offers `()` when a method was named where its result was wanted (through `?.`
  too) and converts the narrower of two number types. Casts are only seen where a type's
  name alone in brackets meets a name or a literal, which valid Cairn never has: `if`,
  `while` and `match` read their own brackets, and were checked.
- **And a stale note.** Every gap the code generator still has said "Phase 2 of the roadmap
  adds this", though Phase 2 is done and none of them is on its list. A gap from the
  current phase or an earlier one now promises no phase; a test ties the current phase to
  README.md's roadmap. `docs/errors.md` no longer says maps and lambdas can't be built.

## 2026-12-03: twelve ideas from Ruby, Go and C++

- **Asked by the maintainer:** read the documentation of Ruby, Go and C++ (Ruby 4.0, Go
  1.26, C++26 were the newest) for what Cairn could adopt.
- **Checked before proposing.** Each idea was held against the spec, the decisions and
  the compiler. Already here: freeing at the end of a block (`using let`), a deterministic
  `Clock` in tests, streams with `yield` (Phase 4), and tested doc examples, which `cairn
  test` already runs (the brainstorm first said decision 0016 had set them aside; the
  compiler said otherwise). Confirmed missing by running the compiler: `GroupBy`, `Map` on
  an `Option`, sorting a list of pairs, and a missing `}` reported at the end of the file.
- **Decided, onto the roadmap.** Phase 4: the list and `Option`/`Result` vocabulary models
  expect, tuples and records that sort, the lost brace found by indentation, a sandboxed
  `run` tool in `cairn mcp`, `[Deprecated]` with fixes. Phase 6: `embed` for prompt files.
  Phase 7: contracts and `fuzz` blocks together. Phase 8: `cairn audit` that names the
  permissions on the way to a flaw, minimal version selection with a pinned compiler, a
  public log of package hashes, a grant for each dependency.
- **Turned down.** Monkey-patching, `method_missing` and string `eval`; goroutines with
  shared memory, zero values and nil interfaces, `go generate`; template metaprogramming,
  the preprocessor, `std::execution`. Static reflection isn't needed: the compiler already
  writes JSON schemas from types for model calls.

## 2026-12-03: every phase from 4 on ends with an audit and a score

- **Asked by the maintainer:** at the end of every phase from Phase 4, an independent agent
  audits security and scores how far Cairn is from enterprise-grade AI application
  development.
- **Decided.** Two fresh agents a phase, read-only, at the highest effort: a security audit
  of the whole attack surface (the compiler on hostile input, the sandbox and bindings,
  `cairn mcp` and `cairn lsp`, secrets, the website, the supply chain), and a score out of
  100 on ten fixed parts with a level table, so phases compare. Only what runs in a release
  counts; a design alone scores at most 1. Critical and High findings are fixed, each with a
  test, before the phase's last merge. `docs/audits/README.md` holds the process, the
  scale and the report shapes.
- **Made to stick.** `scripts/check-audits.py`, in `scripts/check.sh` and CI, fails when
  README.md marks a phase from 4 on as done without both reports, without a score, or with
  a Critical or High finding still open. Tested against a copy of the README with Phase 4
  marked done: it failed for the missing reports, then for an open High, and passed once
  it was fixed.
- **Then eight goals.** The maintainer asked the report to say how close Cairn is to
  solving LeetCode's hard problems, creating packages and building clients for services
  such as Stripe, and took all five further goals proposed: a working AI agent end to end,
  running code a model wrote safely, models writing it on hard tasks, a real application
  (the film recommender the roadmap names), and speed against TypeScript. Each has a 0–5
  ladder in `docs/audits/README.md` that doesn't move; the LeetCode goal is measured on a
  fixed sample of fifty hard problems, five of each of ten kinds, kept by number only. Goals
  found later are added, never removed. The check now wants a Goals section too. The
  template's example row first held guessed numbers; they were blanked so the scorer isn't
  handed an answer.

## 2026-12-03: milestone 9's run, the final numbers

- **What ran.** Five open-weight models through all thirty tasks, on their own and with
  `cairn mcp`: DeepSeek V4 Pro (on Alibaba Cloud), Qwen3.8 2.4T (Alibaba Cloud), Kimi K3.1
  Pro (Moonshot AI), GLM-5.4 (Z.AI) and Beam 1.0 (Together). Beam, DeepSeek and Kimi went
  through a second time, to see how far first-try rates move.
- **What it found.** 480 answers judged: 471 right the first time (98.1%), all 480 in the
  end. By run: Kimi 60 and 60 of 60 first time, Qwen 60, DeepSeek 60 then 56, GLM 59, Beam
  59 then 57. The tasks are too easy to rank these models; that is the headline, and why
  harder tasks come next. The misses were C# and Rust habits, which became four clearer
  errors the same day.
- **What it cost.** $9.00 of OpenRouter credit (plus its fee and tax on the $10), of which
  the results files record $8.84: the rest is the first connection checks, a ten-task rerun
  of Beam to read its answers, and one Qwen answer billed after the harness had stopped
  waiting for it. Prices moved within the run: DeepSeek's second run cost about twice its
  first per task, Alibaba's busy-hour rate.
- **Worth knowing about the numbers.** The harness changed during the run, each change in
  its own commit: real costs from OpenRouter, thinking sent back with every answer, a
  30-minute wait, a worst case set by the longest answer seen, answers kept. The answers of
  the first runs weren't kept; the second runs' were. The checks before a push rebuilt the
  compiler while the last runs went on, so their last twenty or so tasks got the new, clearer
  error messages as feedback; with a miss rate near 2%, that touched few if any answers.

## 2026-12-03: the Phase 3 baseline, 28 out of 100

- **What happened.** A fresh agent, given only the scale and the repository, scored release
  v0.0.37: **28 / 100**, "for early adopters and side projects". Strongest: tooling and
  agents, and documentation (3 each). Weakest, at 1 for designs alone: permissions, AI
  capability, secrets, testing beyond unit tests, observability. The five steps it names
  to reach 50 are Phase 5's permission layer, a typed model call with tools, `Secret<T>`
  with crypto, replay and evals, and traces with budgets.
- **The goals.** LeetCode's hard sample: 44 of 50 (88%, level 4); it wrote and tested
  eleven solutions, timed eight against JavaScript at 0.7× to 5.2×. The six blocked are five
  bit problems (no bitwise operators) and one that needs `Random`. Speed against TypeScript:
  1.31× (level 3). Packages, clients, safe model-written code, models on hard tasks and the
  real application: 0. A working agent: 1 (designed).
- **Findings outside the score.** Private vulnerability reporting is off although
  SECURITY.md sends reports there (confirmed); a recursive DFS overflows at about 4,000 to
  6,000 frames, sooner than JavaScript; the checker accepts any member of `Llm`; `"".Split("")`
  gives `[""]`. The daily fuzz workflow's 0 runs are expected: its schedule reached `main`
  eighteen minutes after the day's slot. The cancelled Mac smoke test it reported was real:
  GitHub had no macOS runner free (a first check looked in the wrong workflow and missed it). Its report is `docs/audits/phase-3-readiness.md`, with these checks after it.

## 2026-12-03: one check a commit, and pushes over SSH again

- **What happened.** Pushes over HTTPS go through the GitHub CLI's login, which may not
  change files in `.github/workflows/` without the `workflow` permission, and this branch
  now changes `ci.yml`. Giving that login more wasn't wanted. Over SSH no such limit
  applies, but the connection had dropped while the pre-push hook ran the four-minute
  check, which is why pushes had moved to HTTPS in the first place. Skipping the hook was
  refused as weakening the check, rightly.
- **Decided.** `scripts/check.sh` leaves a note naming the commit when every step passed
  and the tree was clean, at that commit, from start to end. The hook accepts the note only
  when exactly that commit is what's pushed and nothing has changed since; anything else
  runs the full check. Tested five ways: no note, a matching note, a changed file, another
  commit pushed, an older note. So each commit is checked once, and an SSH push takes
  seconds.
- **Also.** Private vulnerability reporting and Dependabot security updates were turned on,
  as the Phase 3 score had found them off. The Mac smoke test, cancelled three times in
  eleven days for want of a free Apple Silicon machine, ran again at a quiet hour and passed.

## 2026-12-03: milestone 9 done, and Phase 3 with it

- **Done.** The milestone is in all three histories (the expert history's own section and
  timeline rows, a new chapter for the newbie history, a storybook chapter of two panels:
  the price of a right answer, and the first report card), marked done in `docs/phase-3.md`
  with what it adds and what it leaves open, and on the roadmap. The site builds with all 68
  panels and every link and heading checked.
- **Two claims corrected on the way.** The README said code needing a later phase gets an
  error naming the phase; since C0301 stopped promising Phase 2 for gaps no phase has on its
  list, it names one only when one does. The roadmap still said M9 was left.
- **Before the pull request:** an independent review of the whole milestone, on a frozen
  copy of the pushed commit.

## 2026-12-03: the milestone review, and what it broke

- **What happened.** A fresh agent reviewed all of milestone 9 on a frozen copy and found
  fourteen things. The worst: the judge could still be fooled three ways. A fake `Assert`
  hidden in a doc comment's example (the test runner added doc examples after the canaries,
  and the outline check never saw them); `Assert` bound by a pattern, `let (Assert, x) =
  ...`, which the name check's pattern missed; and `let Some = ...` or `let Ok = ...`, names
  the hidden tests use that weren't protected at all. The canaries don't help once `Assert`
  is replaced: a fake can fail exactly the canaries' inputs.
- **Checked first.** None of the 193 answers kept from the run does any of this.
- **Fixed.** `cairn test --no-doc-tests`, which the judge now uses; the protected names are
  every name a task's hidden tests use that its reference solution doesn't declare, plus a
  fixed set; `let` and `var` bindings are read out of patterns, and enum cases no longer
  count. A canary that didn't run (a timeout, a panic at the top of the file) is no longer
  tampering. Every reference solution still passes, and all 193 kept answers are judged
  exactly as before.
- **Also found and fixed.** The new C0301 note had changed what `cairn test` skips and what
  the fuzzer counts: both matched the note's words. They now ask one function beside the
  code that writes the note, a gap promises a phase only from the current one on (once
  Phase 4 is current, its own gaps say so), and a process test covers `cairn test`. The
  budget: a dropped connection is counted at its worst and not resent; a host that ignores
  the length limit can take one request past `--max-dollars`, and the run says so and fails;
  a malformed price is refused. A reply cut off before any code is told so; the harness's
  own failures are retried, not counted against the model; API keys stay out of child
  processes. The page: no crash on a model with nothing judged, every field escaped, spend
  counting failed attempts, and the hosts and open-weights sentences written from the data.
  Fences inside doc comments no longer cut an answer short. The `()` fix is offered only
  on a name or member, the cast fix not on text, and `(string)` and `(bool)` get the right
  advice. The pre-push hook's note is removed when a check starts, and `check-audits.py`
  reads `**High**` and `open` as what they are, with a self-test.
- **The re-check found a fourth way.** `public class Assert` (or `static`, or an attribute
  first) passed: the name check read the compiler's text outline line by line, and the
  outline prints modifiers before `class`. Parsing text was the weakness, so the compiler now
  says what a file declares, from its syntax tree: `cairn check --emit names`. That also
  fixed a function returning a tuple being missed, which made task 018 call a correct
  answer tampering. The canaries now run before the hidden tests, so a slow answer runs out
  of time on those; fences follow Markdown's rules; an attempt that ends in an error three
  times isn't tried again; `?.` on a field holding an optional function gets no `()` fix;
  `check-audits.py` takes a severity's first word and wants "Fixed in" and a commit. All
  193 kept answers are still judged as before.
- **A third pass, a fifth way.** Tasks 003 and 021 have the answer declare a record the
  hidden tests then build their expected values with (`Ok(Version(1, 12, 3))`). An answer
  could declare `Version` as a function that ignores its arguments and returns 0: every
  expected value is then the same, and a wrong answer matches. `cairn check --emit names`
  now says what each name is (`record Version`, `fn ParseVersion`), and every name the
  tests use that the reference declares must be declared the same kind. Also: budget stops
  no longer count toward the three tries an erring attempt gets, and the page names any
  attempt left out after three errors; the audit check's heading rule no longer catches
  "High-level summary"; a `//` comment ending in a fence is a comment.
- **A fourth pass found no way to a false pass.** It tried, on all thirty tasks, records
  that keep their kind but collapse values (a constructor that drops its arguments is
  refused at build, default parameters and generics still compare every field, nothing
  converts implicitly), and found nothing. Its last findings were small and are fixed: a
  correct answer written as a named lambda was called tampering (a function may be one); the
  page missed an attempt whose third error was still among the attempts; the audit check
  now knows a finding written as a heading by its ID (`4-1`), not by guessing at words; a
  fence inside a `"""` string is text. Still not counted: a request a provider refuses with
  429 or 5xx, retried, which the README says.

## 2026-12-04: Phase 3 merged, and the alerts Dependabot couldn't fix

- **What happened.** Pull request 37 merged; release v0.0.38 went out and
  `/bench/models/` went live. GitHub still listed three open alerts on `main`: `ws` (High,
  a memory-exhaustion denial of service) in `.github/deploy`, and two Medium ones in
  `minimatch` under `editors/vscode`. Dependabot's own security updates, turned on the day
  before, had failed four times: GitHub refused the change it tried to make ("invalid or
  unauthorized changes"), and Dependabot's grouped pull request 34 fails the `editors` job
  because the newer `tree-sitter-cli` generates a different `parser.c`. Nothing was going
  to close the alerts on its own.
- **Decided.** Fix them by hand. `ws` comes in through `wrangler` → `miniflare`, which pins
  an exact version, so no override: `wrangler` 4.170.0 → 4.171.0, whose `miniflare` brings
  `ws` 8.23.1. Of the three `minimatch` copies in the extension's tools only one was in the
  affected range (10.2.6, under the `glob` that `vsce` uses to collect the package's
  files); the other two are older than 7.0, which neither advisory reaches. An override
  gives that `glob` `minimatch` 11.0.10 rather than moving `vsce` up a major version.
- **Attempt.** Packaging the extension in a scratch folder failed with or without the
  change (`vsce` found no files there), so it proved nothing. In the repository's own
  `editors/vscode` folder, `vsce` packages the same 200 files before and after. The deploy
  tool, installed as `site.yml` installs it (`npm ci --ignore-scripts`), reports 4.171.0
  and loads `ws` 8.23.1; the real test is the next deploy.

## 2026-12-04: a manager for coding agents stuck on an error

- **Asked by the maintainer:** build the `manager` tool for coding agents, deferred until
  after the OpenRouter step. It was on Phase 4's list as small enough to come earlier, so
  this is Phase 4 work done ahead of the phase's plan, on its own branch.
- **Decided, with the maintainer (decision 0038).** Of three ways in (the agent calls it
  when it thinks to; `check` nudges and the agent calls; `check` hands the bundle over
  itself), the nudge. `check` counts how many edits in a row each error survives,
  following it by code and message rather than place, and marks it `stuck` at three with
  advice to call `manager`. The tool tries each of the compiler's fixes on a copy of the
  agent's file, saying whether it clears the error and how many are left, and hands over
  what `explain` does plus the spec section.
- **The groundwork.** No error code pointed at the spec, so `docs/errors.md` gained a Spec
  column, and `cairn`'s build reads each linked section from the spec itself. Mapping 56
  codes by hand, each was checked against the section's words with a script. Three didn't
  match the word looked for; read in full, two were right anyway, and C0234 (a `let` whose
  value doesn't say its full type) moved from "Type inference" to "Built-in types", which
  is where the spec says a value's type must be known where it's made. Six codes have no section, and say so: the compiler's limits,
  code it can't build yet, and its own faults.
- **A slip, caught.** The branch was first cut from a local `main` that hadn't moved since
  Phase 1, and AGENTS.md suddenly said "Current phase: Phase 1". Nothing had been edited;
  the branch was cut again from `origin/main`, and the local `main` moved up to it.
- **What happened.** Seventeen MCP tests pass, four of them new. Driven over standard input
  like an agent, three edits that keep a C# cast mark it stuck, and `manager` answers with
  the fix tried on the file (it clears the error), the meaning, the corpus program, and the
  "Built-in types" section: about 4.8 KB.

## 2026-12-04: the review breaks the manager's counting

- **What happened.** The independent review of decision 0038's first version found no
  crash, hang or escape from the server's folder in 394 calls, but broke the counting the
  feature rests on, three ways, each reproduced against the real server:
  - An agent fixing four errors from the top saw the fourth, never touched, marked stuck:
    every edit to the file counted against every error.
  - A second, identical error added above a stuck one took its count: identical errors
    were told apart only by their order.
  - An agent trying `Length`, `Size`, `Count`, `Len` in turn was never caught, since
    each guess changed the message and the message was part of the error. A syntax slip in
    the middle reset the count too.
- **Decided.** An error is its code and its place, and the place moves through each edit's
  line diff, which is the lines both texts begin and end with. Only an edit within three
  lines of an error counts as an attempt. While the file has a syntax error, errors that
  vanished are kept. The logic moved to `crates/cairn/src/stuck.rs`, with a test for each
  of the review's cases; replayed against the real compiler, the guesses are caught on the
  third and the slip no longer resets anything.
- **Also from the review.** A 1.2 MB one-line file made a 36 MB answer: quoted lines are
  now cut at 200 characters, a fix's before and after at ten lines, two fixes an error,
  and no second check past 256 KB. The advice is said once in `check`, not on every stuck
  error, and says to send the same `text`. `x.crn` and `./x.crn` now share their counts.
  C0120 isn't followed. `manager` says what it quotes from the file. Three spec links
  stopped short of their rule: a section now includes its subsections, and C0212, C0101,
  C0114 and C0206 were relinked. C0302's rule wasn't in the spec at all, so the spec now
  says what `Main` may take and return, as decision 0021 decided.
- **Set aside.** An attempt made far from its error (changing a declaration twenty lines
  up) isn't counted; counting edits anywhere in the error's function would catch it and
  bring back some of the false alarms. Recorded as open in the decision.

## 2026-12-04: the re-check, and a real diff

- **What happened.** The reviewer re-ran every earlier reproduction (all fixed), threw
  7,092 random `check` and `manager` calls at the server (no failures), and found the new
  counting still wrong in common cases:
  - An edit at the top and another at the bottom made one changed stretch, so every error
    between counted as attempted. Agents often make several edits before one `check`.
  - Inside that stretch, errors were matched by code alone, so a stuck count could move to
    an untouched error with the same code.
  - Four errors on four lines in a row, fixed from the top, left the last one stuck.
  - Any C01 code kept vanished errors alive, `null` included.
- **Decided.** A patience diff that finds each changed hunk on its own (lines unique to
  both versions as fixed points, in order, and the same again between them). Matching
  inside a hunk goes to the nearest error of the code, within three lines. A hunk that
  changed an error's own line counts for that error only; a hunk that touched no error's
  line counts for errors within three lines. Only syntax errors that stop the parser keep
  vanished errors. Replayed against the real server, none of the re-check's cases marks
  anything stuck, except, by the three-line rule, an error three lines under the edited
  header comment (corrected after the third pass pointed it out).
- **Also.** Compiler messages, labels and notes are cut at 500 characters in `manager`, as
  one 200 KB name had made a 2 MB answer. Counts survive the server forgetting one spelling
  of a path while another is held. Line endings alone are no attempt.
- **Left open.** The compiler reports C0209 at the `match` and C0213 at the closing brace,
  away from where they're fixed, so attempts there aren't counted.

## 2026-12-04: the third pass, and holes aren't attempts

- **What happened.** The third pass checked the patience diff directly: 20,000 random
  cases (small alphabets, so many duplicate lines) never put a line both kept and in a
  hunk, never panicked, and the worst 50,000-line case took 0.22 s in a release build.
  Every reproduction from the re-check passed. It found one more false alarm worth fixing
  before merging: filling `todo()` holes around an untouched error, or writing new lines
  under it, counted as attempts at it, because a warning's line counted as a line nothing
  was pointed at. `todo()` is the workflow the server itself recommends.
- **Decided.** A hunk that changes a warning's line is aimed at the warning. Lines only
  added count as an attempt only when they land right next to an error. Two smaller
  findings fixed too: lines are compared without their indentation, so re-indenting is no
  attempt; and the only error of its code in a hunk, before and after, is the same error
  however far the hunk moved it, so a line rewritten as a block keeps its count. Moving a
  function still starts its counts again (recorded as open). Replayed against the real
  server, filling holes and writing on below an error leave it unmarked.
- **Also.** The previous entry overstated one result; it now says which case the
  three-line rule still marks.

## 2026-12-04: Phase 4 begins with four decisions and no code

- **Asked by the maintainer:** whether Phase 4 should start with everything that needs the
  strongest model. Answered: the design everything else rests on, in one batch; the rest of
  the phase's design (hosts, `async`, I/O bindings, npm) after modules are built, since
  building them will change what those designs should say. This is the first batch.
- **Read first.** Chapter 6's sketch of modules, decisions 0004, 0006, 0014, 0018, 0020 and
  0033, and what the compiler does today. Three things the documents didn't say:
  - The checker gives `text[0]` no type at all (`let n: bool = text[0];` passes), and
    `foreach (c in text)` a `string`. Decision 0006's ban on indexing was never enforced.
  - `public` is enforced nowhere: a class's field is readable from anywhere. So nothing
    existing breaks whichever way visibility is decided.
  - The model benchmark's notes say models write `text[i]` naturally. Its published run
    says it happened once in 480 attempts, with a primer that showed `Slice(i..i + 1)`.
    The first draft of decision 0042 claimed more than that, and was corrected.
- **Decided, by the maintainer, from options written out for each** (decisions 0039 to
  0042): a folder is a namespace; `public` means exported and nothing else; `opaque` types,
  walled at the file; an interface the compiler makes on demand, committed only at
  publishing; questions and promises; `text[i]` is a one-character string. The recommended
  option was taken each time.
- **A claim checked.** Decision 0041 says nothing in the library panics outside four kinds
  of promise. Listing every panic the compiled library can raise found three members that
  do: `Insert`, a sort whose key function changes the list, and a buffer's `CopyFrom`. The
  record says what each becomes. (That list was short: the review in the next entry found
  more.)
- **What happened moving the marker.** With `CURRENT_PHASE` at 4, `cairn test` would have
  failed every file with an `async` function: a gap tagged with the phase being built
  counted as left behind, when on the phase's first day it is still to come.
  `later_phase_gap` now counts the current phase. Indexing a string and `foreach` over one
  are retagged to Phase 4, so their message names the phase that has them. A test that used
  `foreach` over a string as its example of a gap nobody has taken on now uses a range kept
  in a variable.
- **Not built.** Nothing of the four decisions. The spec marks each part that isn't built
  yet, because chapters 1 and 2 are the primer the model benchmark hands to models.

## 2026-12-04: the designs are reviewed before they are accepted

- **Attempt.** An independent agent, running on Opus 5.5, was given the four records, the
  spec changes, the plan and the compiler change, and told to find where the designs give no
  answer, two answers or a wrong one. It built the compiler and ran each claim.
- **What happened.** Twenty findings. None argued for a different option than the
  maintainer chose. Seven were High:
  - "Nothing else in the library panics" was false. `"ab".Repeat(-1)` panics today, and the
    record had used that call as its example of a harmless answer. So do a buffer made with
    a negative length, `Sum` and `Math.Abs` on overflow, a string too long, and recursion too
    deep. The record's own list had found two other members (a sort and `CopyFrom`) and
    missed these, some raised by the loader and some by the generated code.
  - The test meant to hold the rule read the checker's table, where panics aren't.
  - A half character was said to print as an escape that the lexer rejects, so decision
    0015's "prints as the code that makes it" couldn't hold.
  - A constant outside the entry file could run code (`let Big = 2147483647 + 1;` panics
    when run), had no defined order across files, and could take its type from another file.
  - The entry file's globals were visible to its whole namespace: the initialisation order
    the design said it had removed.
  - Two `public` functions with one name in two namespaces would be exported to the host
    under one name, which is an invalid module.
  - What makes a type usable as a map key depends on its fields, and an opaque type's
    interface hid them.
- **Decided.**
  - The compiler works constants out; a written type unless a single literal; a circle is
    an error.
  - The entry file's globals are its own.
  - Exports are named by namespace below the root, and only the package being built
    exports.
  - An interface carries what each type can do (be a key, sort, have a schema) without its
    fields.
  - Outside its file an opaque type's fields, cases and constructor don't exist, and its
    methods keep the ordinary rule, so `public` still means one thing.
  - The rule of questions and promises names a fifth kind, running out, and arithmetic the
    library does; its table lists every change, and three tests hold it.
  - `\u{...}` takes half a pair, so one can be written and printed.
  - A test file is a guest of its namespace. The search for a project stops at `.git`.
    `Std`'s namespaces wait for the library's list.
- **Also found.** The `opaque` example was written with `? :`, which Cairn doesn't have.
  The plan had lost streams and `yield`, strings as GC arrays for hosts without JavaScript,
  and buffer release there, each promised to Phase 4 by an earlier record. The first draft
  said "three members" broke the rule; the histories now give the fuller list.
- **Set aside.** Sorting records field by field needs its own decision record before the
  library milestone. How a value arriving from outside (a model's reply, a host, a replay)
  respects an opaque type is one question for three later designs.

## 2026-12-04: a second pass, and a new word, private

- **What happened.** The reviewer went through its twenty findings again: fifteen
  settled, four partly, one with a detail left. It found eight new ones, two of them worth
  settling before the first milestone:
  - Hiding the entry file's globals wasn't enough. A function in `main.crn` reads them,
    and another file, or a test, could call that function before they were set: a null, in
    a language without one.
  - Working a constant out from another file's constant needs that constant's value, which
    the interface didn't carry.
- **Decided.**
  - Nothing sees the entry file. It is the top of the program, a guest of the root
    namespace as a test file is of its own.
  - An interface holds a constant's type and its expression; one step for the project works
    them all out.
  - A guest's declaration that hides one of its namespace's is a warning, not silence.
  - Nothing is named after a root namespace. The search for a project stops at a `.git`
    file or folder.
- **Asked of the maintainer.** With an opaque type's methods usable across the package, a
  helper meant for its own file (`Email.Unchecked`) reopened the wall. Options: a `private`
  modifier meaning this file only, or leave it for the second milestone. Chosen: `private`.
  It was a reserved word, and the one models write by habit; it now has a meaning, Swift's
  `fileprivate` rather than C#'s "this type".
- **Left for their milestones.** A string literal holding half a pair can't travel as the
  name of an import, as literals do today (the library milestone). The edge test's wording
  for arithmetic promises was fixed in the record.

## 2026-12-05: milestone 1 begins: checking a project

- **Attempt.** Decision 0039's modules, starting with what everything else needs:
  `cairn check` across files.
- **Decided, on reading the compiler.** The checker and the code generator both find
  declarations in tables keyed by the name as written, and the checker's types are keyed by
  span. Three choices followed:
  - Inside the compiler every declaration of a project gets its full name
    (`Acme.Orders.Find`), by renaming the declarations in the syntax tree before checking.
    The tables then need no change. Only the places that look up a name *as written* ask
    what it means in that file.
  - Each file gets its own range of offsets, 4 MB wide, so a span says which file it is
    in. Set aside: giving the code generator a "current file". A default value or a
    generic body from one file is compiled while another file's code is being generated,
    and with spans that collide it would read the wrong file's types.
  - A file is checked with every other file's declarations collected, and only its own
    code checked. Its check is kept until its text or a digest of all the files'
    interfaces changes.
- **What happened.** `cairn check` works on a project: a folder is a namespace, `using`
  opens one, a full name works in types and expressions, the entry file and test files
  are guests, and two namespaces can each have a `Line`. The test the milestone asks for
  passes: after a body edit, one file is checked again, not five. Every test from before
  still passes, since a program of one file takes none of the new paths.
- **Found on the way.**
  - With full names inside, a message said "expected `Acme.Money`". A type now prints as
    its short name, and types are compared, never their printed form.
  - Running `cairn build` on a project's file built it alone and reported every name from
    its other files as unknown. Until building a project is done, `build`, `run` and `test`
    say so.
  - The corpus, `explain` and the site's search each assumed an error's example is one
    file. They now take a project folder too.
- **Left for the next slices.** Building and running a project, tests as guests under
  `cairn test`, `private`, constants, the visibility of signatures, and exports.

## 2026-12-05: a project builds into one module and runs

- **Decided.** The whole project is compiled as one program, not file by file and linked.
  Every file's declarations are already renamed to full names, so they are put into one
  syntax tree, each file's types (keyed by span, and each file has its own range of
  offsets) into one table, and the code generator runs once. Set aside: a module for each
  file, joined by imports. It would need a layout for every type agreed across modules,
  which WebAssembly GC doesn't give for free, and nothing asks for it until packages.
- **What happened.** `cairn build` and `cairn run` take no path, a project's folder, or a
  file of one, and build all of `src/`. The module is written beside `cairn.toml` under
  the package's name. Only the entry file's statements become the program's `main`. A
  `public` function is exported under its path below the root namespace (`Orders.Count`).
  The corpus now runs two projects and compares what they print.
- **Found on the way.**
  - The entry file's top-level variables were visible to every file's functions, because
    the code generator has one table of globals. Decision 0039 says nothing sees the
    entry file. A global is now found only from the file that declares it.
  - A record printed as `Shop.Orders.Line(Quantity: 3)`. Values print the short name, as
    messages do.
  - An error in another file than the one named was reported under the named file's
    path, with a line number from the wrong text. Errors are now grouped by the file
    their span is in.
  - My sample used an enum case bare outside a `match` (`Square(2.0)`), which Cairn
    doesn't have. The sample was wrong, not the compiler.
  - The test that records what the projects print wrote nothing when asked to record,
    because the recording branch left the loop early. Seen only because the files
    weren't there afterwards.
- **Known and left.** A project's module carries no table of lines, since that table
  holds one file's lines. `cairn test` on a project is the next slice, and needs it less
  than a stack trace does. `cairn run file | head` ends in Node's "write EPIPE" stack,
  for one file as for a project: the loader doesn't expect its output to be closed early.

## 2026-12-05: a project's tests run

- **Decided.** A project is built once for its tests, with every test file in it, and the
  runner calls only the tests of the files that were named. Each file with top-level
  `let`s gets its own function that makes them (`cairn.setup.N`), and a test is run as:
  a fresh copy of the program, its own file's setup, the test. Two ways were set aside:
  - One `main` that makes every file's `let`s. A `let` that panics in one test file
    would then fail every test in the project, and each test would pay for all of them.
  - A build for each test file. Fifty test files would compile the project fifty times.
- **What happened.** `cairn test` works in a project, on its folder or on any of its
  files, with `test` blocks beside the code and doc examples too. The command's code for
  one file was split into parts both paths use (the file as tested, the run, a result),
  so a program of one file goes through the same code as before, and its tests pass
  unchanged.
- **Found on the way.**
  - Globals were found by name alone, so two test files with a `let sample` would have
    shared one. A global is now found by the file that declares it and its name. That
    replaces the special case for the entry file from the slice before.
  - A stack frame said `Shop.Billing.<tests/billing/alone.crn>.Boom`: a guest's full
    name, which nobody can write. A frame now names a function as it was written
    (`Boom`), as a message does. Set aside: the full name for functions in `src/`. It
    says more when two namespaces have a `Find`, and less consistently, since a method's
    frame already names its type short. The place beside the frame will say the file once
    a project's module has its table of lines.
  - An `Assert` that fails in a function of another file was reported under the test's
    file with the other file's line number. The place now says its file.
  - `async int Later() => 1;` in a project doesn't stop its tests: an `async` function
    is refused only where it is called. So a gap in one file skips the project's tests
    only when something uses it.
  - C0211 for a name two files of one namespace declare points at the second and doesn't
    name the first file. Decision 0039 says it names both. To fix with the other rules.
- **Known and left.** With one file's error nothing in the project is tested, which is
  what a build of one program means, and is harsher than it was for a folder of
  separate files.

## 2026-12-05: private is built, and the entry file says why

- **Decided.** A `private` declaration gets the kind of full name a guest's has, with its
  file's path in the middle (`Acme.Orders.<src/orders/find.crn>.Twice`), so two files of a
  namespace can each have one and no other file can write either. Nothing else in the
  compiler had to learn about `private` declarations for that. A `private` member is
  checked where a member is used: the type remembers where each private member is
  written, and a use from another file is refused.
- **Decided, a step from the record.** Decision 0039 says a file's interface leaves its
  `private` declarations out. It keeps their names and nothing more. The error for using
  one from another file (which the same record asks for) has to know it is there, and a
  check that depended on something the interface didn't hold would go stale. Changing a
  private declaration's signature still checks no other file; adding or renaming one
  does.
- **What happened.** `private` is a keyword in the lexer, the parser, both editor
  grammars and the three hand-written syntax files. Three codes: C0245 for a name the
  entry file declares, C0246 for something private to another file, and the warning
  C0250 for a file's own declaration hiding its namespace's.
- **Found on the way.**
  - A bug the slice would have introduced. A build took every declaration's signature
    from the first file's kept check. With private signatures out of the interface, that
    check can be older than the private function it describes, and the build compiled a
    two-parameter function as a one-parameter one. A build now collects the declarations
    afresh. The test for it was run against the old code first, and failed there.
  - An assignment `t.total = 3` reported the private field twice, since an assignment
    reads its target twice. One is kept.
  - With a `Twice` private in two files, the bare name's error named one file and the
    full name's error the other. Both now name the first.
  - Nothing tied the spec's list of keywords to the lexer's, so the spec still called
    `private` reserved after the lexer didn't. A test now compares both lists.
  - My test for the build bug called `ToInt` on a `long`, which Cairn doesn't have. The
    test was wrong, not the compiler.
- **Known and left.** A kept check's own copy of other files' declarations can still be
  stale in the same way. Nothing reads it but the tools of milestone 2, which will have
  to take declarations from the project and not from one file's check.


## 2026-12-05: constants, and only the entry file runs code

- **Attempt.** Decision 0039 says a top-level `let` outside the entry file is a constant,
  which the compiler works out, so that no file's code runs before another's. Built as a
  declaration of its namespace, like a function: renamed to its full name, collected into
  the symbols, checked in its file, and worked out once for the whole project.
- **Decided: the values are worked out outside any one file's check.** A file's check is
  kept until an interface changes, and a constant's value is in no interface. Working the
  values out inside a check would leave them stale; it would also put other files' types
  into the file's own table, which the build merges. So the database has one more step,
  made again after every edit: it reads each value's parts at the types the checker gave
  them, and says what is wrong with a constant in that constant's file.
- **Decided, a step from the record.** Decision 0039 says a constant's interface holds
  "the type and the expression as written". It holds the type only. Another file's check
  needs the type, and nothing else of it: the values are worked out from the project's
  declarations, not from the interfaces. So editing a constant's value, like a function's
  body, checks no other file again, and a test counts it.
- **Decided, two more steps.** A constant is a number, a string or a `bool`: the values the
  compiler can write into the program as they are (records, lists and enum cases stay on
  0039's list for later). And number conversions (`long(Max)`) and `Math.PI` are allowed in
  a value, since `long(Timeout) * 1000L` is the only way to widen an `int` constant.
- **What happened.** Four codes. C0241 for anything at the top level of a source file that
  would have to run (a `var`, a statement, a call, a list, a `let` of a pattern) and for a
  statement in a test file; C0242 for a constant that needs its type written; C0243 for a
  circle, whose note names the way round; C0244 for arithmetic that doesn't fit or divides
  by zero. The circles are found with Tarjan's algorithm on a stack of its own, so a chain
  of 200,000 constants needs no deep stack.
- **Found on the way.**
  - The program's arithmetic had to be matched, not assumed: `-7 / 2` is `-3`, `-7 % 2` is
    `-1`, a `float`'s `%` is done as `double`s, strings are ordered by UTF-16 code units
    (so `"～" < "😀"`), and `-x` is `0 - x`, which overflows for the smallest `int`. The
    `constants` corpus project prints each constant beside the same sum done at run time.
  - A `double` joined to a string can't be a constant: its digits are written by the host
    (`String(n)` in JavaScript), and the compiler would have to agree with it to the last
    digit. It is C0241, with that reason.
  - The first sample used `2147483647L + Acme.Limits.MaxRetries`, a `long` and an `int`,
    which Cairn never mixes. That is what led to allowing conversions.
  - An entry file's global used from another file was an unknown name. It is C0245 now,
    like the entry file's functions.
  - A build test compared two modules and found them equal: nothing used the constant, and
    a build leaves out what nothing reaches. The test now exports a function that uses it.

## 2026-12-05: what a signature may name, and what a declaration may be called

- **Attempt.** The last of decision 0039's rules for names and visibility: a signature
  names only types at least as visible as itself (C0247), nothing is called after a root
  namespace (C0248), and nothing has the full name a folder gives (C0249).
- **Decided.** C0247 walks the signatures as written, not as resolved types, so the error
  can point at the type's name in the signature. How far each type is seen comes from the
  project's declarations, and it is already part of a file's interface (`public` and
  `private` are printed there), so a kept check stays true. A test makes a type less
  visible and sees the file that uses it checked again.
- **Decided, three smaller steps.**
  - What an interface asks for is as visible as the interface. Its members carry no word,
    and taking them as the package's would have let a `public` interface ask for a type
    no other package can name.
  - C0249 covers any declaration, not only a type as the record says: a function called
    `Orders` beside `src/orders/` hides `Acme.Orders.Find` just the same. For the same
    reason a function and a type of one namespace can't share a name in a project (C0211),
    which a program of one file still allows.
  - C0248 is for declarations, the entry file's and test files' globals included, and not
    for locals: a local hides a name only inside its own block, as any local does.
- **What happened.** Only a project has C0247: in a program of one file everything is the
  program's own, and the examples are unchanged. In the corpus, `shop` broke it: its
  exported `Count` took a `List<Line>` whose `Line` wasn't `public`. The project was wrong,
  so its `Line` became `public`.
- **Also.** C0211 across files now says which file the other declaration is in. Two
  folders that give one namespace already stopped a project from loading; a corpus project
  now shows it.

## 2026-12-05: file and line in a project's panics, fmt on a project, and an example

- **Attempt.** The rest of milestone 1: a project's module had no table of lines, `cairn
  fmt` wanted a path, and `examples/` had no program of several files.
- **Decided: the table of lines lists its files.** The `cairn.lines` section named one
  file. It now lists the files the code came from, and each entry says which; a program of
  one file has a list of one. Three readers change together: the compiler's, the loader's
  and the source map that carries the table through `wasm-opt`, which now lists the files
  as its sources. A project's panic reads `at Total (src/orders/total.crn:2:12)`, after
  optimising too, and a failed test's frames say the same.
- **Decided: `cairn fmt` with no path inside a project formats the project**, under
  `src/` and `tests/` only, from whichever folder it is run in.
- **What happened.** `examples/12-shop` is four files in two namespaces with three tests.
  Writing it, I left out `using Shop;` in the `Shop.Orders` files and got ten errors of
  `unknown type Money`: correct, since a namespace doesn't see its parent's declarations,
  and no help at all. An agent would hit that on every new folder. So an unknown type or
  name that a namespace the file doesn't open has now says which, and offers the `using`
  as a fix, placed after the file's last `using`. That is a step outside the record, which
  asks for nothing of the kind; it is what the AI-first rule would ask.
- **Found on the way.** Two old doc comments in `symbols.rs` had drifted onto the wrong
  functions. A test file's frames name the setup function `main`, which is what it is
  called in a program of one file too; left as it is.
- **Not done, on purpose.** CI's step that every example is listed in the spec still
  checks `.crn` files only; `scripts/check.sh` checks the folders too. Changing CI is a
  workflow change, left for when a workflow next changes.

## 2026-12-05: milestone 1's review, and what it changed

- **Attempt.** An independent agent, with no part in the work, reviewed the milestone and
  tested it: 152 tool calls over half an hour, with a small crate of its own that drove
  the database directly.
- **What happened.** Three High findings, five Medium, ten Low, and nits. Two of the High
  ones were the recurring fault, a program that passes `cairn check` and fails to build:
  two `public` functions with one export name, and a kept check gone stale because a
  file's interface left out type parameters and default bodies.
- **Decided.**
  - Test files' functions are never exported; an entry-file and a root-namespace
    function of one name are a new error, C0251.
  - The interface was patched, and a test now makes every one-line and one-word deletion
    to a sample project and compares each kept check with a fresh one. It was run with the
    fix taken out first, and failed on the default body, as it should.
  - The third High finding was cost: each file's check collected the whole project and
    kept its own copy. Collected once after each edit and shared, 300 files went from
    6.1 s and 2.9 GB (the reviewer's figures) to 1.1 s and 70 MB, and 1,000 files from
    more than 29 GB to 3.4 s and 343 MB.
  - Messages: rather than change the forty-odd places that print a declaration's name,
    one pass over a project's diagnostics shortens every full name that names a
    declaration. It leaves alone the two codes whose point is a full name (C0239, C0249),
    namespaces, fixes, and two declarations of one short name in one message.
  - A root namespace named after a standard module is refused at load, rather than
    looking the standard names up first: either way one of the two would be unreachable.
- **Left, and why.** File-own private members in two `extend` blocks of one type go with
  `opaque` in milestone 2. `--watch` not seeing new files, `./` in the JSON paths, and
  `public let` in the entry file are listed in the phase notes as known gaps.

## 2026-12-05: databases and a framework, designed

- **Attempt.** The maintainer asked which database features agents rely on, whether
  Cairn should support databases natively, and whether it should have a framework as
  .NET and Rails are. A round of research came first, then four questions with three
  options each, then two records.
- **What the research found.** Wrong table and column names cause most failed generated
  queries (over 80% of execution failures in one study of the Spider and BIRD
  benchmarks), and prompting reduces them without ending them. Agents destroying data is
  already decision 0033's first demonstration. The advice on that is the same
  everywhere: limits enforced outside the prompt (roles, previews, row caps, restore).
  Agents working in parallel get a database of their own. Rails argues its conventions
  are a map for agents, but no controlled benchmark was found.
- **Decided, by the maintainer.** SQLite and Postgres behind one `Db`; SQL checked at
  compile time against the project's migrations; an official framework for AI services,
  in its own repository, after packages exist. Each was the recommended option.
- **Decided while writing.** A query is an ordinary interpolated string passed to a
  parameter of type `Sql`, with each `{...}` a bound parameter, as Entity Framework
  Core's `FromSql` does: C#-trained models know the form, and injection can't be written.
  The schema comes from the migrations, not from a live database as Rust's sqlx does, so
  a build needs nothing running.
- **Refines decision 0033.** Postgres's database part is native, not a generated client;
  0033's status line says so.
- **Not settled.** An unchecked form for SQL built at run time; how `Db.Read` is written
  (with Phase 5's scoped capabilities); whether PGlite and sqlite-vec are ready when
  their phases come; the framework's name.

## 2026-12-05: the review of decisions 0043 and 0044

- **Attempt.** An independent agent read both records against the decisions they rest on
  and the compiler's own lexer.
- **What happened.** Fifteen findings, four High, none against a chosen option.
  - The example in the record and the spec didn't lex: an interpolated string stops at a
    newline. Queries on several lines are raw strings now.
  - Where a `{...}` may stand wasn't said. Inside SQL quotes, as a name or in `order by`
    it would bind the wrong thing or nothing. It may now stand only where a typed value
    may; "injection can't be written" became "a value can't change a query's text", and
    `like` patterns are named as what that leaves.
  - The program held the connection string. The host opens the database now and the
    program is handed a `Db`, which is what decision 0033 already asked for, and a
    read-only grant is a read-only connection, enforced by the engine.
  - A statement's kind was read from its first word. It is worked out over the whole
    statement, with a list of each dialect's functions.
- **Decided while settling them.**
  - `Db.Schema` is dropped: a program can't write a statement that changes tables, and if
    it could, the schema the compiler checked against would be wrong. Only the tool
    migrates.
  - `Query<T>` replaces `All<T>`: `List.All` already means something else, and
    C#-trained models reach for `Query`.
  - Refusals happen at load, as chapter 3 says: the compiler writes the tables a program
    touches into the module for the grant to be compared with.
  - SQLite tables must be `STRICT`, and the database keeps a table of applied migrations
    so that drift is found when a `Db` is opened.
  - Decision 0044 claimed a server binding in Phase 4 that no phase has, and grants for
    each route that chapter 3 doesn't offer. The first is now owed by Phase 4's design of
    hosts; the second is an open question.
- **Left open, in the records.** Transactions and row caps on Durable Objects; changing
  a column on SQLite; the vector syntax (to Phase 6); a package's own migrations.

## 2026-12-05: the fuzzer went red on indexing a string

- **What happened.** The daily run on `main` (seed 2, 60,000 programs) found four kinds
  of break of "a program with no errors builds", all from `text[i]` or a `foreach` over a
  string. Decision 0042 made both valid, and the merge of that design took them off the
  fuzzer's list of known gaps, taking the rule about gaps a later phase brings to cover
  them. It doesn't, for a changed copy of a program that used to build.
- **The real fault** was in the checker: `text[i]` had no type, so nothing done with it
  was checked. `""[0].Count` and a string stored into a byte passed `cairn check`.
- **Decided.** `text[i]` is a `string` to the checker now, as 0042 says, so those are
  errors where they are written. The two gaps go back on the fuzzer's list until
  milestone 3 compiles them.
- **Found on another seed.** Seed 31 gave an internal compiler error older than this
  work: `panic("x")[w]` lost its `never`, so a sort key made of it passed the check and
  no code was made for it. An index of what never arrives is `never` now.
- **After.** Seeds 2, 5, 7 and 31 are clean at 60,000 programs each.

## 2026-12-05: milestone 2 begins: opaque types

- **Attempt.** Decision 0040's `opaque`: a record, an enum or a class whose fields, cases
  and constructor exist only in the file that declares it.
- **Decided: `opaque` is a word only before `record`, `enum` and `class`.** Making it a
  keyword everywhere would have broken any program with a variable of that name, for no
  gain: the parser looks one token ahead. The tree-sitter grammar does the same through
  its keyword extraction, and the regex grammars with a lookahead.
- **Decided: one place refuses.** The check for a member private to another file
  (`Checker::reach`) is already called wherever a member is read, written, called or
  constructed, so an opaque type's fields, cases and constructor are refused there, and
  patterns in one more place. Eleven ways in were tried from another file; all are C0252.
- **What a file offers.** The word is printed in the interface, so toggling it checks the
  users again. The fields stay in what the database compares, so a change to a hidden
  field still checks other files again: more than decision 0040 asks, and safe. Narrowing
  it to "can be a key" is left for when it costs something.
- **Found on the way.** A typed hole offered `e.Value`, a hidden field, as one step away,
  and would have offered another file's private members the same way. Both are left out.
- **Not built.** The schema rule (Phase 6).

## 2026-12-05: the interface is printed, and the tools cross files

- **Attempt.** The rest of milestone 2: `cairn check --emit interface`, an `interface`
  tool for agents, and the language server and `cairn mcp` working on a project.
- **Decided: the queries for one file stay as they are.** `ide.rs` is 1,400 lines written
  for one file: names as written, offsets into the text. In a project the checker's
  names are full and its spans are in each file's own range. Porting every query was
  one way. The other, taken: give the queries what they expect. `check/view.rs` makes a
  local view of a file's check, each full name replaced by the name that file writes
  for it and the file's spans moved back to its text. The database asks each file's
  queries in that file's own words and joins the answers by full name.
- **Decided: a rename proves itself on a copy.** The edits are applied to a second
  database with the same layout. It must have no error the first lacks, and the new name
  must be found in as many places as were edited. Where the old name is written in full
  (`Acme.Orders.Find`), the place found isn't the bare name, and the rename refuses and
  names the file.
- **What happened.** The printed interface is made from the parsed tree, as the
  interface the database compares is, by a second printer that writes Cairn. The
  milestone's three promises are tests: a rename across three files, eleven ways into an
  opaque type refused, and an `mcp` session that writes code against `Shop.Orders` from
  its interface alone.
- **Found on the way.** Hover on a name declared in another file showed only its type:
  the declaration is another file's to describe, so the database asks that file. A test
  of mine pointed `definition` at the word `Subtotal` inside a string's text, not at the
  name in its hole, and was told, rightly, that nothing is declared there.
- **Left.** Constants have no hover or rename; completion after a namespace's name; one
  project a server; no watching of the disk for new files.

## 2026-12-05: milestone 2's review

- **What happened.** An independent agent drove both servers with scripts of its own and
  found eleven things, one of them High: a rename across files that changed what the
  program printed and was accepted. Renaming `Tag` to `f`, where the entry file had a
  local `f` used three times, gave three edits and no error; the check counted three
  places for the new name and was satisfied. It was counting the wrong `f`.
- **Decided.** The rename's proof is now about places, not a count: asked from the
  declaration in the renamed copy, the new name has to be found at exactly the edited
  places.
- **Also fixed.** A bare case name (`d is Sent`) reached inside an opaque enum, since
  bare names in patterns went another way than `Enum.Case`. A project whose `src` is a
  link let `cairn mcp` read outside its folder; such a project no longer loads. The
  server now reads a project's folders at every question, so a file an agent has just
  written is seen. A name written in full is recorded by the checker, which is what
  AGENTS.md already asked of every way of resolving a name. The printed interface shows
  that a parameter has a default, keeps `extend` blocks under `--public`, and hides an
  interface's private member. The grammar lets `opaque` be assigned to.
- **Corrected in the spec.** It said the printed interface states whether a type can be
  a key, has an order or has a schema. It doesn't; the compiler's own copy holds what
  decides them.
- **Left.** The first question after an edit still copies the project's declarations for
  each file that writes the name.

## 2026-12-05: two researches, and ten features adopted

- **Attempt.** The maintainer asked for every feature Cairn should have given what it
  alone can do, researched by two independent agents. One took the builders' side (what
  AI teams and coding agents struggle with); the other compared Cairn with other
  languages and with WebAssembly's direction. Each read the roadmap first.
- **What happened.** About seventy-five proposals after merging. Nine were reached by
  both: durable runs, provenance of values, OpenTelemetry from the capability layer,
  statistical evals, checked prompt templates, a pull-request summary of an agent's
  reach, the call chain behind a capability, fixes for habits from other languages, and
  exact money.
- **Decided, by the maintainer.** The merged top ten (decision 0045). On the one point
  the researches disagreed, how values from outside are kept from sensitive calls, the
  maintainer chose tags kept by the host with a compile-time check where it is cheap,
  over `Untrusted<T>` on every string.
- **Two findings were faults in the spec.** Chapter 5's schema table left optional
  fields out of `required` and put a choice at the root, which one large provider's
  strict mode refuses; another provider drops the limits `[Range]` writes. Corrected now.
  And nothing stopped a task outliving the function that started it.
- **Candidates, not adopted.** Kept here so they aren't lost; each had a source or was
  marked as judgement in the reports.
  - Small: power asserts; `dbg(x)` that `publish` refuses; a strict lint profile (no
    `Unwrap`, `todo` or `JsValue` outside tests); `is not` binding after an early
    return; list patterns; holes that respect `uses`; `llms.txt` and the primer
    published now; recordings that know they are stale; pinned model snapshots; a lint
    for vague tool descriptions; `cairn check --emit tools`; MCP tools pinned by hash; a
    limit on concurrent model calls; a scripted model for tests; embeddings typed by
    model; `AGENTS.md` generated from the project; opaque types in schemas through their
    own `Parse`; a trace as an eval case; model text never rendered as markup; no code
    at install or build; `Truncated` and `Filtered` in `ModelError`.
  - Medium: prompts as checked templates; typed context for tools; typed partial
    streaming; prompt caching from what the compiler knows is fixed; a context budget
    and compaction; fallback models in the host; record rules checked on model output;
    typed agents and hand-offs with narrower grants; a step budget counted
    deterministically; fakes for capabilities in tests; evals cached by what they depend
    on; a guard against invented packages; a `trace` tool; a debugger with stepping
    backwards; `decimal` and `Money`; JSON decoding with paths in its errors; images,
    audio and PDFs in prompts; a labelling queue; batched model calls; grammars for
    local models; a translated, test-checked corpus; records as JavaScript objects.
  - Large: code mode in Phase 6; WebAssembly components and WASI 0.3; grants for each
    request and customer; an agent's bill of materials.

## 2026-12-05: both researches kept whole, and every proposal owed a verdict

- **Asked by the maintainer**, while decision 0045 was being written: record the whole
  of both agents' results, and validate each proposal before Phase 4 ends.
- **What happened.** The two reports are in `docs/research/` as they were handed back,
  unedited, each headed with what it is: a model's output whose sources nobody else has
  read yet. `docs/research/README.md` has a row for each of the 83 things they proposed
  or warned against, 56 of them still to validate.
- **Decided.** Validating means the sources are opened and read, the proposal is weighed
  against the line and the decisions it touches, and a verdict is written in a record:
  adopted, declined or deferred to a named design round. It is part of milestone 8, and
  `scripts/check-audits.py` fails a Phase 4 marked done while any row still says "To
  validate".
- **The ten already adopted are owed the same.** Decision 0045 chose them on the
  reports' own evidence. If a source doesn't hold, a later record amends it.
- **Noted while copying.** Report A cites an "E22" that its own list of sources doesn't
  have.

## 2026-12-05: the second round of Phase 4's design, four records

- **Attempt.** Design what milestones 5 to 7 build before building any of it: hosts,
  `async`, the `uses` rule with the first bindings, and npm with TypeScript.
- **Read first.** Chapters 3, 4 and 7, and the code. Two facts shaped everything: the
  checker has never enforced a `uses` clause, and every `async` function is C0301. The
  spec's plan for `await` still said JSPI with compiler-made state machines as the
  fallback, "decision pending browser support".
- **Checked outside.** Web searches on 5 December 2026, mostly secondary sources: JSPI
  reported on by default in Chrome 137, Firefox 153, Safari 27, Node 24.20 and Deno 2.4;
  nothing confirming Bun; one project's report for Cloudflare's `workerd`; Wasmtime
  reported with GC on by default and WASI 0.3. None of it was run here, so decision 0046
  calls the versions reported and makes CI the test of a host.
- **Put to the maintainer, four choices.** JSPI only for `await`; JavaScript hosts only
  for v0.1; the npm package carries the compiler as WebAssembly; values reach TypeScript
  copied to plain objects. All four as recommended.
- **Found while writing decision 0048.** Chapter 3 put "a function that uses whatever
  its argument uses" under "not in v0". With `uses` enforced that makes
  `names.Select(n => Load(n))` an error, and `Http.Serve(handler)` too, which decision
  0046 had just written. Three more choices went to the maintainer: how a function
  passed as an argument is charged, whether serving is `Net`, and what an `extern` may
  claim. Chosen: borrowed and the caller pays; `Serve` on its own; an `extern` always
  has a `uses` clause.
- **Decided along the way, not asked.** A program reaches only the JavaScript modules
  its host hands over. One random generator, the host's secure one. `Fs` and `Env` wait
  for Phase 5. Names cross to TypeScript as written. The permission errors get codes
  C0260 to C0269, since chapter 3's example used C0301, which the compiler has since
  given to "not built yet".
- **A slip caught.** The first two records were dated 6 December; the machine's clock
  said the 5th. Corrected before anything was committed.
- **Written.** Decisions 0046 to 0049; chapters 1, 3, 4, 6 and 7; the phase plan's rows
  for milestones 5 to 7; the roadmap; the three histories. The home page's list of
  hosts lost Bun, to match what is promised.
- **The independent review** (a fresh agent, read-only) returned seventeen findings,
  seven of them High. What it broke, and what changed:
  - **The borrowed rule was a list of what is forbidden, and had gaps**: a generic
    parameter (`Id(f)`), a wrapper (`Some(f)`), a constructor. It is now a list of the
    three things that are allowed. The first draft also read "kept" from each body,
    which doesn't fit a check made against other files' interfaces and would let a
    library's API change with no change to a signature. Dead end. Borrowed is now read
    from the signature alone, and a kept function that uses nothing is written
    `uses Nothing`, the one addition to what can be written.
  - **Two ways round `uses` through JavaScript**: an `extern` naming a global
    (`fetch` under a claim of `Clock`), and a JavaScript function coming back with a
    bare type. Outside the standard library an `extern` now names a module or declares
    `Ffi`, and a function from JavaScript carries `uses` on its type. The Vite plugin
    would have resolved any installed module; the build's configuration now lists them.
  - **`Http.Serve(handler);` as a statement broke two of the records' own rules.** It is
    `await Http.Serve(...)`, which lasts as long as the host serves. Events from the
    page became streams, so the standard library hands the host nothing to keep.
  - **`Task.All(names.Select(n => Load(n)))`, decision 0048's headline example, was
    cancelled by decision 0047's own rule**: the tasks belonged to `Select`, which
    isn't `async` and returns a list. The owner is now the nearest `async` call.
  - **Cancellation "ending as a panic does" contradicted chapter 2**, where a panic
    can't be caught, and would have skipped `using` blocks. Cancellation now unwinds as
    `return` does; a panic still ends the program, and the record says what that costs
    a server.
  - **An agent's `tools:` list fits neither rule.** Not settled here: Phase 6 designs
    it, and whatever it is allows more than milestone 6 does, so nothing that passes
    then stops passing.
  - **Browsers were marked promised with no CI job.** They now wait for one like every
    other host, Safari on a macOS runner.
  - Smaller: `null` coming in from TypeScript is `None`; a map with record keys crosses
    as pairs; the seed is drawn at the first map, not at start; the records now say
    which earlier ones they amend (0005, 0010, 0043, 0045).
- **Checked by the reviewer against vendors' own notices**: Firefox 153, WebKit's fix,
  and Wasmtime 47 from its release notes. Cited from memory and not opened: Chrome 137.
  Not traced: Safari's version number, Node 24.20 (another source says all of Node 24),
  Deno 2.4. Decision 0046 now sorts them that way.
- **A second independent review, of the revised text**, since the first had changed
  the core rules. It found one Critical and four High:
  - **The rewritten borrowed rule still leaked**: `(() => f)()` and
    `[1].Select(x => f)` return the borrowed function from a lambda that is itself
    only called or passed on. The rule had said what may be done with the lambda and
    nothing about what the lambda does. It is now about every mention of a borrowed
    function, wherever it is written: a call of it, or an argument to another borrowed
    parameter. Each escape the two reviews found becomes a corpus program in M6.
  - **Nested function types and generic containers had no rule.** Now: a bare
    function type is borrowed in every parameter position, only the outermost `uses`
    is relaxed, and type arguments match in `uses` exactly.
  - **A binding to an object's member could reach any global** through
    `constructor`, under a claim of `Dom`. Outside the standard library a member
    binding now declares `Ffi`.
  - **Ownership had no roots.** The host as caller, a task handed to TypeScript, and
    what a cancelled promise is in JavaScript are now said. Awaiting a cancelled task
    no longer panics: the awaiter is cancelled in turn.
  - **`await Http.Serve` never finishes, so "ready when the import finishes" could
    never be true of a server**, and an edge worker can't wait at its top level. A
    program is started once it is serving, and on a worker it starts with the first
    request.
  - Smaller: host streams say what they hold while nobody asks; `preventDefault` is
    said when subscribing; example 07's top-level fetch fails under `cairn test`;
    a statically imported module can't recover from a panic; the lockfile is to list
    JavaScript modules; rows added to the TypeScript table; the grammar gained `uses`
    on a type and dotted capability names.
- **The reviewer's verdict**: 0046 and 0049 fit to accept; 0047 and 0048 fit after
  these fixes, which are sentences and not a redesign. No third review was run; the
  tests of milestone 6 are where the rule is next attacked.


## 2026-12-06: milestone 3 begins, with strings you can index

- **Asked first.** Four choices before building: tuples, records and enums sort
  automatically, field by field; all 4,803 films go into the repository as data, since a
  program can't read a file before Phase 5; the Cairn recommender matches the Rust
  version, the one with no stemmer and no fuzzy-matching library; it lives in
  `apps/films/`. All four as recommended.
- **Built: decision 0042.** `text[i]`, `text.Get(i)`, `CodeAt`, `string.FromCode`,
  `Runes`, and `foreach` over a string, on the host's own `charCodeAt`, `substring` and
  `fromCharCode` builtins after Cairn's own bounds check. `text[i] == "("` compares two
  numbers. `Split("")` now splits between units, as the record says.
- **Half a character.** A Rust `String` can't hold `\u{d83d}`, so the lexer gives it a
  segment of its own (`StrSegment::Half`), built from its number when the program runs.
  The record's other idea, keeping every literal as UTF-16 units, would have touched
  every use of a literal for the sake of one rare value. One cost: a constant can't hold
  a half, and says why (C0241).
- **Single quotes are C0122**, with a fix to double quotes. Widened while writing it: a
  model is as likely to write a JavaScript `'hello'` as a C# `'a'`, so both get the
  error, each with its own message. Both editor grammars read single quotes as a string.
- **A test that leaned on the gap.** `cairn test`'s test for "a gap this phase brings"
  used `foreach` over a string; it now uses `await`. An `async` function nothing calls
  is left out of the build and raises no gap, so the test awaits one.

## 2026-12-06: records, tuples and enums that sort (decision 0050)

- **Decided.** Chosen by the maintainer from three: automatic, field by field, like
  equality. Opt-in with `: Ordered` (as Rust's derive and C++'s `= default` are) and
  tuples only were the others.
- **Built.** The checker's question "can this be put in order?" became "why not?", so
  C0229 and C0204 can name the field in the way: "`Film` can't be put in order: its
  field `Art` is a `Poster`". The code generator makes one compare function per type,
  as it does for `==`, and `Sort`, `Min`, `Max`, `<` and `CompareTo` all use it.
- **`Some` before `None`, by the rule, not as an exception.** `Option` declares `Some`
  first, so a sorted list of `int?` ends with its `None`s, which is where Postgres puts
  `NULL` when sorting up. Rust puts `None` first; a special case for one type was the
  price of matching it.
- **A small inconsistency found and closed.** `CompareTo` on a `double` and a sort
  disagreed about NaN: a sort counted it as the largest, `CompareTo` as equal to
  everything. Both now use the sort's order.
- **Two error programs' examples stopped being errors.** The corpus used a record and
  `bool` as things that can't sort; both now do. Rewritten with a class, which still
  can't.

## 2026-12-06: the members models expect, and the library brought to its rule

- **Built.** On lists: `GroupBy`, `CountBy`, `Distinct`, `Zip`, `SelectMany`, `Chunk`,
  `Partition`, and `Get(i)`. On `Option` and `Result`: `Map`, `AndThen` and `OrElse`,
  typed through the same inference the list members use, so a lambda's parameter is
  known from what it is called on.
- **Decision 0041's changes.** `Insert` is `InsertAt`, and `Insert` gets a fix to it;
  `TryGetValue` and `ElementAt` get fixes to `Get`. `"ab".Repeat(-1)` is `""`, and
  `Bytes(-1)` an empty buffer. A sort whose key function changes the list now sorts a
  copy of what the list held when it began, instead of panicking.
- **Two shapes chosen here, for the list's record to confirm.** `CopyFrom` given a longer
  buffer copies what fits and returns how many it copied: a harmless answer, so not a
  question after all. `Chunk(0)` counts as `Chunk(1)`: every element is kept, nothing
  panics. The record had left both open.
- **`ElementAt(i)` gets a fix to `Get(i)`, not to `[i]`.** The record asked for `[i]`, but
  a fix that rewrites a call into brackets needs the whole call, and this check sees
  only the name. `Get` is the safe one of the two.

## 2026-12-06: the film recommender in Cairn, and a bug in the Rust version

- **Attempt.** Port the Rust version of the film recommender, the one with no stemmer
  and no fuzzy-matching library, and give the same answers on the same films. Cairn
  can't read a file before Phase 5, so the films are compiled in: `tools/export.rs`
  reuses the Rust version's own loading code, so the Cairn version sees exactly what
  the Rust version does, and writes 930 KB of Cairn string literals, 60 KB at most each.
- **What happened.** The first export had a director for every film and nothing else:
  no genre, no keyword, no actor. The Rust version's JSON reader waits for a closing
  quote after `"id": 28` that never comes, so it never reads another key in that entry,
  and genres, keywords and cast all start with a number. It also drops every escape
  (`Léa` came out `L00e9a`). The Rust version had been recommending on the
  director alone, and mostly on which films come first in the file.
- **Put to the maintainer**, since the choice of reference rested on a claim of mine
  that turned out wrong: match the bug, fix the Rust version first, or install Go and
  match that. Chosen: fix it. Go, .NET and Python's `nltk` weren't installed, so none of
  the other three versions could run here.
- **Fixed in the film repository**, pull request 100: the end of a pair ends its value,
  and escapes are decoded. Checked against Python's `json` on all 4,803 films: every
  genre, keyword, director and first three cast names agree. The project's app may read
  that repository but not open pull requests there, so it was opened from the
  maintainer's account.
- **Then the port.** Nine files checked with no errors at the first try. The five
  well-known titles matched at once; then every eighth film, 601 of them, all identical
  to the fixed Rust version. Cairn took 20 seconds for all 601; the Rust version took ten
  minutes, nearly all of it reading the CSV again for each run.
- **Needed and not there:** `Math.Log` and `Math.Exp`, for TF-IDF and the score by year.
  Added. The Rust version's fuzzy ratio counts a title's length in UTF-8 bytes and its
  edits in characters, so the port does both (`Runes()` and a byte count).
- **The Rust version walks hash sets**, whose order changes from run to run, so the tool
  that records its answers runs it twice on each film and leaves out any film whose
  answers differ.

## 2026-12-06: the list written down, and held by tests

- **`docs/stdlib.md`**: every member, its signature, question or promise, and status;
  the namespaces under `Std`; `Std.Crypto`'s names. Accepted by the maintainer as the
  v0.1 list (decision 0051).
- **Three tests, `tests/stdlib.rs`.** One reads the code generator and the loader for
  every panic they raise and fails on one the compiler's new table, `PANICS`, doesn't
  list. One calls every member at its edges. One compares the page with the checker's
  table, member by member and kind by kind; a fourth fails when the recommender calls a
  member the page doesn't list.
- **The readers were wrong twice before they were right.** The panic reader took the
  first `string_const` before a call to `panic`, which in `objects.rs` was a `(` from
  printing a record; the message is the last one. The member reader took `0..Math.Min`
  for a member called `Math`. Then, to see that the tests can fail, the old `Repeat`
  panic was put back: both caught it.
- **Example 04 wrote `using Std.Collections;`**, which isn't a namespace; any `using` under
  `Std` passes unchecked today. The line is gone from the example, and checking such a
  `using` waits for milestone 6.
- **The JSON benchmark** takes its characters with brackets now, as the TypeScript one
  does: from 2.37 to 1.47 times TypeScript's time.

## 2026-12-06: the first ten research proposals validated

- **Sources opened** by an agent fetching each page, with a question for each.
- **Two didn't hold as cited.** The two papers behind "other languages' names as certain
  fixes" don't state the figures quoted, in their abstracts, and their full text couldn't
  be read here (no PDF reader installed). Report B's advice to keep a fallback for JSPI
  was out of date: JSPI is at phase 5, standardised, on the WebAssembly proposals list.
- **One held only in part.** Gleam's `echo` warns when a package is published with one
  left in; the report said it refuses.
- **Adopted by the maintainer:** power asserts (milestone 4), `is not` binding and list
  patterns (a record before milestone 5), `dbg` (Phase 8), and a decision on `decimal`
  before the payments client. 46 rows remain.
- **Recorded.** Run twice on each of the 601 films, the Rust version gave different
  answers on two (films 1784 and 2704), so `tests/answers.crn` holds the Cairn version to
  the other 599. The Cairn version had matched one run of the Rust version on those two
  as well.


## 2026-12-06: milestone 3's review

- **One High.** A `CompareTo` of the wrong shape (returning a `string`, taking another
  type, or static) made a type sortable, and the build then emitted invalid WebAssembly
  (C0399). A class with such a `CompareTo` already crashed `Sort()` before this
  milestone; `<` on records and records holding such a type widened it. Now only
  `public int CompareTo(T other)`, with `T` the type itself, is an order; any other is
  C0229 or C0204 with a note naming the shape wanted. A corpus program shows both.
- **The new tests had holes.** A message counted as listed if a table entry began with
  it, so `""` or `"i"` passed; a panic whose message wasn't written out as a literal was
  never seen; and the loader passed an engine's own words through for any trap it didn't
  know. Now a message must begin with a table entry, one the reader can't see fails, and
  an unknown trap says "a bug in the compiler", a kind of its own in the table. Planting
  a `CairnPanic(m)` in the loader made the test fail, as it should. `Option`, `Result`,
  `Math` and the static members gained their calls at the edges, and the check of the
  recommender reads only the page's tables.
- **Smaller.** Two halves written next to each other (`"\u{d83d}\u{de00}"`) are now the one
  character they make, so a project's constant can hold an escaped emoji and a `match`
  sees it as the same arm as `"😀"`. A string literal is keyed by its UTF-16 units, which
  removed a false "this arm can never match". `"".Split("")` is `[]`, as `foreach` visits
  nothing. `OrElse` to a `Result` whose error is `void` is no longer refused.
- **Docs that overstated.** "601 of 601" had already been corrected to 599 held and 2 left
  out. The spec and decision 0050 now say where a NaN counts as largest (a sort, `Min`,
  `Max`, inside a structure) and where it doesn't (`<` on two numbers).
- **Left as known gaps.** `Distinct()` in a generic function on a type that can't be a
  key passes the checker and fails to build with no place, as `ToSet()` already did.
  Rust and C# round an exact half differently when formatting; no film's rating meets it.

## 2026-12-06: a fuzzer break, emojis by name, and 🐸 Kermitted

- **The fuzzer on a new seed (13)** found an old break, there before milestone 3: in
  `if (c) Maybe.Nothing else Maybe.Just(panic("x"))` the open `T` of one branch was filled
  from the other's `never`, giving `Maybe<never>`, which can't be built. `Option` already
  refused the same shape. Now a `never` part fills nothing, and the value is C0234 like
  `Option`'s. A corpus program keeps it.
- **Two requests from the maintainer, for fun.** "Native support for emojis" had four
  readings; the maintainer chose shortcodes in strings, with GitHub's gemoji names
  (decision 0053). gemoji's list (413 KB, MIT) was downloaded once, with the maintainer's
  approval, and a script makes the compiler's table from it. `\:` and not `\e{}`, since
  C# 13's `\e` is the escape character.
- **`🐸 Kermitted` before every commit's type**, by default, on every branch. The first
  line has to keep its type for the release script, so three places were put to the
  maintainer: a trailer, the first line, or the body. Chosen: the first line, before the
  type. A `prepare-commit-msg` hook adds it; `git config cairn.header` changes or drops
  it; `scripts/next-version.sh` reads past any header to the type. Tried in a scratch
  repository: a plain commit, one with its own header, an amend, the header off, and
  another header.

## 2026-12-06: the benchmark guard, tripped by its own benchmark

- **What happened.** CI's `bench` job failed on milestone 3's pull request. The JSON
  benchmark now takes characters with `text[i]`, and the job builds every benchmark with
  the last release's compiler too, to compare; that compiler answers `text[i]` with
  C0301, so there was nothing to compare against. The local check doesn't run the
  comparison, which is why it passed here.
- **Decided.** The script's own way out: a `Bench-slower(json):` line in a commit
  message, which lets one benchmark go unchecked until the next release can build it.
  The guard is back for JSON from the release this pull request cuts.

## 2026-12-06: milestone 4 begins: fixes certain or a guess, and `cairn fix`

- **Every fix now says whether it is certain.** A certain fix is the only thing the code
  can have meant: `null` → `None`, `new` dropped, a C# cast, single quotes, another
  language's name for a member, `using` for the one namespace that has a name, a
  widening conversion. Sixteen sites. The rest (the nearest spelling, an added `await`,
  `var` for `let`, missing match arms, closing a string at the end of its line) are
  guesses. `with_fix` stays and means a guess, the safe default; `with_certain_fix` is
  new. The flag reaches the JSON, `cairn mcp`'s manager, and the language server, where a
  certain fix is the preferred quick fix.
- **`cairn fix [--dry-run] [file or folder]`** applies the first certain fix of every
  problem, round after round until none is left (at most ten), and says what it changed
  and how many guesses remain for someone to choose.

## 2026-12-06: a lost `}`, power asserts, and buffers a test leaves behind

- **A lost `}` is found where it was lost.** The parser still gives up at the end of the
  file; then the indentation is read, as Ruby's `syntax_suggest` does: the first line that
  starts no deeper than a line with an open `{`, and isn't its `}`, ends that block. The
  error points at the `{`, with a fix (a guess) after the block's last line. A file that
  doesn't show its blocks by indentation keeps the old error, since nothing can be read
  from it.
- **Power asserts.** A failed `Assert.True(cart.Total() <= limit)` shows
  `cart.Total() = 120` and `limit = 100`, each side once, in order, as written; a literal
  side is left out. It reads the source the line table already carries, so it works
  across a project's files, and a corpus project's report gained a line.
- **A test that leaves a buffer fails**, naming where it was made. The first try caught
  nothing, which turned out to be right: the compiler already frees a buffer that never
  leaves its block. Only one handed back and kept is caught, which is why none of the
  repository's 54 tests fails the new check. The stack is taken with a plain `Error`, not
  a `CairnPanic`, since it isn't one and the rule's tests count every `CairnPanic`.

## 2026-12-06: a `context` tool, because an agent's tokens cost money

- **Asked.** Context matters to an agent and it is expensive: can Cairn do something about
  it? Two answers, both taken: a tool now, and a decision record on context as a budget.
- **Built.** `context` in `cairn mcp` hands over, for one declaration, what changing it
  needs, in place of the files around it: its whole text; the signature and doc comment
  of each declaration of the project it uses, without bodies; then each place that uses
  it, its tests apart. All of it fits a `budget` in tokens (four characters to a token,
  default 2,000), filled in that order; `notShown` counts the rest. On `12-shop`, `Total`
  comes back in about 200 tokens: five uses, one caller, one test.
- **What went wrong first.** A record's fields were listed one by one after the record
  itself, so a field is now skipped when its record is already there. Pointing at a local
  was meant to be an error; it gives the function it is in instead, which is what an agent
  editing that function wants.

## 2026-12-06: context is a budget (decision 0054)

- **Asked.** The second half of the maintainer's question: what Cairn does for agents
  written in it, whose every call resends the whole conversation.
- **Sources read.** The caching study and LangChain's account held (41–80% and 49–80%).
  Anthropic's caching docs gave the mechanics: four markers, a minimum length, a write
  that costs more than a read, so a misplaced marker is worse than none. Cloudflare's
  code-mode post wasn't marked experimental, as the research said, and its 99.9%
  measures tool definitions, not whole tasks.
- **The maintainer asked why, twice**, before choosing: why a typed error rather than
  Claude Code's automatic compaction, and why markers placed for you rather than by
  hand. The answer to the first was the product running with nobody watching: a summary
  nobody wrote costs money and can pass fetched text off as history. A middle option
  (compact, but keep the summary's trust tag) was added and not chosen. Both
  recommendations were then taken, with tool results cut by type and code mode moved
  into Phase 6.
- **Built.** The record's first part: `references`, `outline` and `interface` take a
  `budget` (default 8,000 tokens) and say `notShown`. The test needed a bigger project
  than `12-shop`, whose whole interface is 185 tokens, under the smallest budget allowed;
  the film recommender's is about 800.

## 2026-12-06: a `run` tool that grants nothing

- **Built.** `run` in `cairn mcp`, from Ruby's `irb`: an agent sends a program as text
  and gets back what it printed, how it ended (an exit code, a time-out, or a panic with
  its message and frames) and how long it took, without writing a file. A program with
  errors comes back as `check` would give it, unrun.
- **What "refused" means today.** Research row A-S11 asked that `run` report the capability
  calls a snippet tried and was refused. No capability can be called yet (bindings are
  milestone 6), so a program's only effect is printing. `run` grants nothing and refuses,
  before running, anything that declares a capability or an `extern`, naming each and
  what declares it: the load-time refusal chapter 3 promises when a host grants less
  than a program declares.
- **A bug found by trying it.** A program that filled its 256 MB heap came back as
  "timed out" after two seconds of a thirty-second limit: Node is killed by a signal
  when it runs out of memory, which leaves no exit code, and no exit code had been read
  as the time limit. The two are told apart now, and it says it ran out of memory.
- **Not capped yet.** Memory a `Buffer` takes lives outside the heap Node limits; only
  the time limit stops a snippet that allocates one too large. Said so in the guide.

## 2026-12-06: the review of decision 0054

- **What it found.** Four High findings, eleven Medium. `context` wasn't bounded: a
  declaration over the budget came back whole, and the count left out the JSON around
  each entry, so `Total` in `12-shop` took about 310 tokens, not the 200 claimed here
  earlier today. It was also quadratic: four minutes for a record of 1,500 methods,
  because `Database::view` copies a single file's whole syntax tree on every call and
  `context` called it once per name. In the design: clearing one result at a time would
  rewrite the provider's cache on every call; a writing tool whose result was too large
  would be told it failed and run again; the note on a cut result sat inside the value;
  `context:` was a name another proposal (A-M1) wants; and `Agent`'s errors had no room
  for a `ModelError`.
- **Fixed.** `context` measures the answer as sent, cuts a declaration to whole lines,
  includes its doc comment, tells tests apart by the project's roles rather than a folder
  name, and resolves names through one view: about a second for the 1,500 methods.
  `outline` fills whole declarations first, then shows a type too large for what is left
  with the members that fit. The record and chapter 5 now clear in bulk down to six
  tenths, never answer a writing tool with an error for its size, keep notes outside the
  value, call the budget `maxContext:`, add `AgentError.Model`, limit the cache warning
  to prompts that start a conversation, and say what the benchmark doesn't show about
  code mode.
- **Not taken.** The reviewer counted 29 open rows for report A; there are 31, two of
  them "To validate" with a note after it.

## 2026-12-06: `[Deprecated]` (decision 0055)

- **Asked.** Three questions, all answered with the recommendation: the word `[Deprecated]`
  with C#'s `[Obsolete]` fixed to it, a message and an optional `use:`, and always a
  warning.
- **Found first.** The checker read no attribute at all: `[Obsolete]` on a function did
  nothing and said nothing.
- **Built where references are.** A use can be a call, a type in a signature, a member
  after a dot, or a name in another file. The editor's `references` already finds every
  one of them, so the warnings are made after the checks, in `db.rs`, from the file's
  own view: one pass for a single file and for a project, and the language server,
  `cairn mcp` and `cairn fix` get them with no work of their own. A file whose text
  can't mark anything skips the pass.
- **`use:` beside it.** The replacement has to be in the same namespace, or on the same
  type, so the fix is one name changed where it is written. Tried on a copy of `12-shop`:
  `cairn fix` switched `Shop.Orders.Total(order)` in `main.crn` and `Total(order)` in a
  test file, and left `line.Total()`, another declaration of the same name, alone.
- **Not used on the repository's own code.** The milestone asks for each tool to be used
  once on it. Nothing in it is on its way out: the film app's `Utf8Length` looked like a
  candidate, but it saves the allocation `ToBytes()` would make. Marking something to
  tick the box would be a fiction, so the notes say so.

## 2026-12-06: `cairn why`, the reach report, and the GitHub Action

- **Built.** `cairn why Net` lists each declaration whose `uses` names the capability and
  every chain of calls that reaches it, ending at the program, a test, or something
  nothing calls. The chains come from `references` and the function each reference sits
  in, so they cross a project's files, and a tool passed to an agent (`tools: [GetOrder]`)
  counts as a use. Until milestone 6 checks `uses`, this is what the code declares, not
  yet what the compiler holds it to.
- **The reach report.** `cairn check --emit reach` prints it all as JSON, with the
  interface, the places that can stop the program (`Unwrap`, `[]`, `panic`, a test's left
  out, since a test that stops on a wrong value is doing its job) and the holes.
- **The Action.** `action/` checks a pull request, puts each problem on the diff with its
  fix, runs the reach report on the pull request and on its base (a second worktree), and
  posts the difference as one comment kept up to date. Sites are compared by their text
  rather than their line, so code that moves isn't new. Every value from outside reaches
  its scripts through `env:`, the release it downloads is checked against `SHA256SUMS`,
  and the comment's marker reaches `jq` through the environment, not written into the
  query. It is tested without GitHub by `scripts/test-action.mjs`, including a message
  that tries to forge a second workflow command. CI's `reach` job uses it on this
  repository's own pull requests; the first real run will be the pull request that brings
  it.
- **A slip caught by the test.** My first sample base report was written with `echo`,
  which turned its `\n` into real newlines; the JSON didn't parse, the base read as
  empty, and everything looked new. The script treats an unreadable report as empty on
  purpose (a path new in the pull request has none), so the test now builds its fixtures
  as objects.

## 2026-12-06: `let ... else`, list patterns, and the second batch of research

- **Chosen against the recommendations.** The maintainer picked Rust's `let ... else` over
  C#'s `is not`, and a `..` that binds nothing over C#'s copy. Both choices remove
  something hidden: a name declared inside a negated test, and a copy made at every step
  of a recursion.
- **Exhaustiveness without new machinery.** The usefulness algorithm works on
  constructors, and a list has as many shapes as lengths. A list became two constructors,
  empty or "a first item and the rest", which follows `[]`, `[a, b]` and `[first, ..]`
  exactly. Items after `..` count from the end, which that chain can't follow: when they
  can't fail they ask only for that many more items, and when they can, the pattern
  counts as covering nothing for certain. Sound, if sometimes it asks for one arm more.
- **The note that was wrong.** My first note for C0125 told people to write
  `xs.Slice(1)`; `Slice` takes a range. The test program hit the same mistake first,
  which is how it was caught: the note now says `xs[1..]`.
- **Every walker.** `let ... else` puts a block where only an expression used to be, so
  every pass that walks a `let`'s value (rename's uses, the field rule, what never
  finishes, the open types, `break` detection) now walks the `else` too. The editors'
  tests parse the new run-corpus program with the regenerated tree-sitter grammar.
- **Batch two.** Fourteen proposals read against their sources: seven adopted, the
  debugger not, two deferred to milestone 6's design, two rules. Two sources didn't say
  what was claimed for them. Twenty-nine proposals remain before Phase 4 ends.

## 2026-12-06: the home page in few words (decision 0058)

- **Asked.** The site read like a chore; keep the interface and the animations, cut the
  text. An independent agent measured the live page (1,370 visible words, 10.9 screens)
  and twenty well-designed sites. The maintainer took its proposal and all three bolder
  ideas, and left the six habits to apply where they fit.
- **Built.** The landscape first, with the runner moved to the first section; seven
  sections of one idea each; Camp 4, the pebbles and the summit register, drawn with the
  landscape program's own `Ridge` and `stonePath`, so `art.js` and `landscape.crn` are
  untouched. At 1440×900 the cairn, "Stack a stone" and the time of day now fit the first
  screen (the bar ends at 874 px); on a phone the mountains start about two thirds of a
  screen down, where they were 2.3 screens down.
- **Two slips on the way.** Replacing the "Why" section through to the end of "Agents"
  would have taken "Editors", which sits between them, with it; the script's check that
  each piece of text appears exactly once stopped it before anything was written. And the
  old phase cards still showed under Camp 4: a class's `display: grid` beat the `hidden`
  attribute, so `[hidden]` now always hides.
- **The budget.** `scripts/check-words.py` counts what a visitor reads without clicking.
  The first count was over in four places, partly because it counted a code pane's header
  and a lone `→` as prose; with those left out and the status chips, numbers and the
  camp's caption trimmed, the page is 312 words.
- **Found on the way.** The badge said "Phase 4 · 0 of 8": it counted only milestones
  marked "Done", and M1 to M3 say "Built and reviewed". And a History test compared the
  journal's newest heading, backticks included, with the index's title, which drops them.

## 2026-12-06: the review of milestone 4

- **What held.** About forty programs using the new syntax ran correctly, the full test
  suite and a new fuzz seed passed, and `run` gives a snippet nothing but printing.
- **High: "certain" wasn't.** A `[Deprecated(use:)]` fix counted as certain when the
  replacement had the same types, so `cairn fix` could swap a call's named arguments
  (`Span(from: 2, to: 10)` became `Between`, whose parameters run the other way: 8 became
  -8), drop a default, or switch to a name the caller's own file declares for something
  else (7 became 12). Certain now needs the same parameter names, no defaults, the same
  capabilities, and no other declaration of the name in the caller's file; each case has a
  corpus program and is a guess.
- **Medium.** An `else` ending in an `if` or a `match` whose every branch leaves was
  rejected (the block was checked as wanting `void`, and two `never`s joined to `void`).
  The Action passed when `cairn check` didn't run: no report read as no errors. A file
  name could put a link or an `@mention` into the bot's comment; everything from a pull
  request now sits in code spans, and the test tries a hostile name.
- **Low, also fixed.** A record or tuple after `..` now counts as covering; `let x = 5 else`
  gets the dead-`else` warning; a loop of calls is named as one in `cairn why` and no
  longer taken for where a chain starts; an interface's implementation isn't counted as a
  call; `[Deprecated]` on a record's positional field is C0254 instead of being ignored;
  `run` caps its buffers' memory too (`--wasm-max-mem-pages`), which ends with "out of
  memory for buffers"; `cairn --help` lists `why` and `--emit reach`.
- **Left.** Checking a downloaded release's provenance in the Action with
  `gh attestation verify`, rather than only its checksum from the same release: worth
  doing, untested here, so it is noted on the pull request rather than shipped blind.

## 2026-12-06: the release that didn't start, and two fuzzer breaks

- **The release.** Pull request #49 merged, and the release failed before any job ran:
  "a workflow file issue". The `reach` job had been added to `ci.yml` with
  `pull-requests: write`, and the release calls `ci.yml` with nothing but
  `contents: read`, on purpose, so no job that builds holds a token that could publish. A
  called workflow can't ask for more than its caller grants, so GitHub refused the whole
  run. `reach` is now a workflow of its own, on pull requests only; the release stays as
  strict as it was. Nothing on the pull request showed it: the release runs only on `main`.
- **The daily fuzz job** had gone red on the commit before milestone 4: seed 3 at its full
  60,000 programs. My runs that morning used 18,000 a seed and missed it. Reproduced on its
  own commit in a separate worktree, it was a method named `Err` (and one named `Some`):
  inside the class, the checker read a bare `Err("...")` as `Result`'s case, as it always
  has, and the code generator called the method. The code generator now builds `Some`,
  `Ok` and `Err` before looking at a type's methods, as the checker does.
- **On today's code** the same seed found something else: an arm `Err($"{text.Slice(i..i + 1)}")`
  of a `match` used as a statement, whose `Ok` type nothing says, checked clean and failed
  to build. The range in `Slice(0..1)` has no type of its own on record, and the check for
  open types took that for a part from a later phase and excused the whole value. It now
  looks inside a range instead.
- **And one more.** Rerun at full size on the fix, seed 3 found `"a" + Up`, a function
  joined to a string, which checked clean while `$"{Up}"` and `Console.Print(Up)` were
  already C0204. String `+` accepts anything that can be printed and had forgotten that a
  function can't be; it now says so, as the other two do.
- **The same bug, a third time.** The test that renames every name in the corpus failed on
  the new program: renaming the method `Err` also renamed the bare `Err("...")` calls,
  because the checker recorded each bare name for the editor before deciding what it
  meant. Rename's own safety check refused, so nothing broke, but references and rename
  now skip a bare `Some`, `Ok` or `Err` call, as the checker and the code generator do.

## 2026-12-06: milestone 5 begins: one loader for every host

- **Started** milestone 5 with its first checkpoint, hosts (decision 0046), split so the
  maintainer can check in between pieces.
- **The loader** now finds out where it runs: Deno and Bun each read the module and print
  their own way (Deno through `Deno.readFile` and `Deno.stdout`, Bun through Node's
  modules), and both say themselves whether the loader is the file being run
  (`import.meta.main`). An edge worker may not compile WebAssembly from bytes, so
  `instantiate` also takes `options.module`, a module the worker imported already
  compiled; such a module uses the string imports in place of the engine's built-ins.
- **Only Node is installed here.** The other hosts are tested in CI, which is the only
  place a host counts as promised anyway.
- **Six hosts on the first try.** With Deno 2.9.6, Bun 1.4.5, `workerd` and Playwright's
  Chromium 159 and Firefox 159 installed (pinned in `tests/hosts/`, their install scripts
  left off: the binaries come as packages of their own), seven programs from the run
  corpus printed exactly what the corpus expects on Node, Deno, Bun, `workerd`, Chromium
  and Firefox. Safari needs its automation switched on with `sudo`, which only the
  maintainer can do here, so it is tested on a macOS runner in CI, where the job can.
- **CI's first run: two failures, both real.** Bun on Linux refused to start: its npm
  wrapper needs the install script the job leaves off (on macOS the script had run after
  all, which hid it); the test now runs Bun's own binary from its platform's package.
  Safari ran six programs of seven, and on the seventh `WebAssembly.Module.imports` threw:
  it can't describe every module's imports. The loader listed them only to find the
  string constants, which are imported under their own text, so it now answers each name
  with itself through a proxy and lists nothing.
- **Every host passes in CI.** The second run: Node 24 and 22, Deno, Bun, `workerd`,
  Chromium, Firefox and Safari on GitHub's macOS runner, seven programs each, all as the
  corpus expects. Chapter 7's table now says so, host by host, for a program that doesn't
  wait; a program that waits is promised when the job runs one, in the next checkpoint.
  (My first edit of the table dropped its rows for standalone runtimes, mobile and TVs and
  put JSPI versions from memory in place of the ones it reported; caught in the diff and
  rewritten with every row and the table's own notes.)

## 2026-12-06: a hash nobody outside can predict

- **Why not just add a seed.** Maps hashed strings with FNV-1a and numbers with a
  multiply and a shift, and the table takes a hash's low bits. In both, a change in a
  key's high bits never reaches the low bits, whatever the hash starts from: `a` and the
  same letter with bit 15 set land in one place under any seed. A `long` was worse: its
  two halves were folded together before any mixing, so four billion keys shared each
  hash. A seed alone would have changed nothing an attacker needs.
- **Built.** SipHash-1-3, written into the module by the code generator, under 128 bits
  from `crypto.getRandomValues`. Numbers go in as their bytes and strings as their UTF-16
  units, read in the module itself. `bool` and `byte` keep the old mixing: too few
  values to fill a table.
- **Drawn later than the record says**, and on purpose: decision 0046 has the seed drawn
  the first time a program makes a map or a set; it is drawn the first time a key is
  hashed, which is never earlier, and keeps an empty map made at start from asking an
  edge worker for random numbers it won't give yet.
- **Held to the real thing.** A hash can't be seen from a Cairn program, by design, so
  the module exports its three hash functions (and no seed) and a host test compares
  them with Rust's `DefaultHasher`, which is SipHash-1-3 under a key of zeros (13
  answers), and with a second implementation written from the paper, itself checked
  against the paper's vector (841 keys, every length of a string's last block).
- **Two records met.** Decision 0036 keeps keyed algorithms out of Cairn programs,
  because WebAssembly can't promise constant time; decision 0046 asks for a keyed hash in
  every program. Chapter 7 now says how both hold: the rule is about cryptography, the
  hash guards a table's speed and no secret, its steps don't branch on the seed, and the
  platform's keyed functions are asynchronous, which a map lookup can't be.
- **What it costs.** JSON parsing and the prompts benchmark didn't move. The grid search,
  which adds a `Cell(int Row, int Col)` to a set in its inner loop, was 22% slower:
  SipHash ran once for each field. A key made only of numbers is now hashed as one
  message, its numbers' bytes in order (two `int`s: five rounds for eight), still plain
  SipHash-1-3 and held to the reference by the same test. That leaves the grid search
  12% slower than before, 1.21 times TypeScript where it was 1.08: the price of a hash
  that is a keyed function in fact and not in name. Accepted on the commit
  (`Bench-slower(bfs)`); a lighter mixing for number keys would win most of it back and
  be a guess where SipHash is a proof, which is the maintainer's choice to make.

## 2026-12-06: `await`, the first piece: a task is the host's promise

- **Found first.** The checker has accepted `await` since Phase 1 and nothing had ever
  run one, so two rules of decision 0047 were simply not there: `await` in a function
  that isn't `async` was accepted, and so was a task nobody waits for. They are C0258 and
  C0259 now, and the builder is the smaller half of this piece.
- **Built.** An `async` function compiles as any other, and `await F(x)` is a call. A
  call that isn't awaited where it is made packs its arguments into a struct that begins
  with the code to run them; the loader runs that through `WebAssembly.promising` and
  hands back the promise, which is the task. `await` on a task is one import, wrapped in
  `WebAssembly.Suspending`. What a task produces crosses the host in a one-field box, so
  one import and one export serve every type.
- **Which calls are plain.** The `await` marks the call beneath it, and the call takes
  the mark before it generates its arguments. One mark was not enough: in
  `await f(await G())`, with `f` a function value, the inner `await` would have left the
  outer one believing its call had been taken. Each `await` now puts back what it found.
- **A panic in a task, twice.** The loader first learned of one from the task's promise,
  a turn of the event loop late, so the code that started a task which panicked at once
  went on and printed its next line. The export that runs a task now tells the loader
  when it finishes, and `await` tells it when it pauses; a task that comes back having
  done neither has panicked, and the loader throws into the code that started it there
  and then. What is left, and chapter 4 says it: a stack the host had already resumed
  runs as far as its next `await`.
- **`await (a, b)` of tasks that produce nothing** had no answer, since a tuple can't
  hold `void`. All of them producing nothing gives nothing; a mix is an error that says
  to await the empty one on its own.
- **A crash on the way.** A task kept in a top-level `let` took the compiler down: a
  global that isn't a number starts as the empty string, and a task is not a string.
- **The module says what it needs**, as decision 0046 asked: a `cairn.needs` section, a
  name to a line, read by the loader before it starts anything. A program whose every
  `await` is on a call never pauses, carries no need, and runs where it always did;
  that was checked by taking JSPI away from Node. `cairn build` puts the section back if
  the optimiser drops it, and CI builds a waiting program all three ways.
- **Hosts.** Node 24, Deno 2.9.6, Bun 1.4.5, `workerd`, Chromium 159 and Firefox 159 ran
  both waiting programs here. Bun and `workerd` were the two decision 0046 could not
  confirm, and neither needed a setting. In CI, Safari on GitHub's macOS runner ran both
  as well, and Node 22 refused both at start, as it should.
- **The fuzzer, on a seed it had never run**, found nothing in `await` and one break left
  from milestone 4: `let b = panic("x") else { ... };` passed the checker and the builder
  refused it as "destructuring a `void` value". A value that never arrives now ends the
  code there, as a plain `let` of one does. Run again, the same seed found the same break
  with `todo()`, whose type nothing says; that is caught too.
- **Two examples went from skipped to failing**, and only the full check's last steps
  showed it. `cairn test` skips a file whose every gap belongs to a later phase, and an
  `async` function's body used to be one such gap, whole. Compiled, the bodies in
  `07-async-fetch` and `09-ai-agent-tools` reached a `?` on what `Http.Get` gives and a
  call to `Agent(...)`, and both were reported as gaps no phase has taken on. They are
  the standard library's, and say so now; `valid/later-phase-in-async.crn` holds it.
- **Tasks have no `==`.** Comparing two was accepted by the checker and refused by the
  builder with a message that named no phase. It is the checker's error now, as for
  functions.
- **Three tests had `await` as their example of what isn't compiled yet.** They now use
  `await foreach`, which is true until streams are built.
- **Not built yet**, each a C0301 that names Phase 4: a lambda that awaits, an `async`
  function used as a value, an `async` method called through an interface. And with no
  message, because nothing can reach them yet: `Task.All` and `Task.Race`, owners and
  cancellation, streams.

## 2026-12-06: `await`, the second piece: lambdas, function values and interfaces

- **The checker had the lambda wrong.** Decision 0047 says a lambda whose body awaits is
  async and its type a function that gives a `Task`; the checker gave it the type of what
  its body produced. So `(int x) => await Double(x)` passed as a `Func<int, int>`, and
  passing it where one was wanted would have compiled to a call that gives a promise
  where a number belongs. It gives a task now, and where a plain function is wanted it is
  C0204, saying that it awaits.
- **A task can't be printed.** With the lambda's type right, `$"{twice(2)}"` passed as
  interpolating a task, which the builder only knew to call a Phase 4 gap. It means a
  missing `await`, and the checker says so, as it does for a function: one rule for both,
  where there had been three copies of the function's.
- **An async lambda is two functions.** Its body is compiled as an ordinary function of
  the closure and its arguments, and the closure's code starts that as a task. An `async`
  function used as a value is the same: the value's code starts the function.
- **An interface's async method goes through one function per method** that calls
  through the table. Awaited where it is called, that is a plain call; otherwise it is
  what the task starts from. The table had left async methods out on purpose, since a
  task couldn't be started yet; they are in it now with their plain signature.
- **`Task.All` and `Task.Race` move to the next checkpoint.** Both cancel the tasks they
  don't wait for, so they come with owners and cancellation, not before them.
- **Hosts.** A third program that waits runs on every host in CI: these three ways to
  start a task, a default method among them. All six local hosts ran it.
- **The fuzzer found a slice with no type.** On seed 12, `return text[..k];` passed as a
  `List<string>`. The checker gave a string's slice no type at all, under a comment that
  it would wait for milestone 3; milestone 3 came, and the builder learned to compile it,
  but the checker was never told. `text[a..b]` is a `string` now, as decision 0042 says,
  and no program in the repository had leaned on the missing type.
- **And a range fit anywhere.** The next seed turned that program's slice into
  `return [..k];`, a list of ranges, and it passed as a `List<string>`. A range has a
  type, `Range<int>`, but `Range` is one of the standard library's opaque types, and
  every one of those is accepted wherever anything is wanted, since most aren't
  described yet. A range is described in full, so it is the exception: it fits where a
  range, or something not known yet, is wanted, and nowhere else.

## 2026-12-07: owners and cancelling (decision 0059)

- **Three questions first.** `max:` couldn't limit tasks already running, "if one fails"
  needed a meaning a value can say, and a race of `Result`s needed a "first". The
  maintainer chose `Task.All(inputs, f, max: n)`, the first `Err` failing a batch, and
  the first task to finish winning a race. Decision 0059 records them, with how
  cancelling runs, which was the builder's to decide.
- **The host can't tell which stack it resumes.** The first plan kept "the task running
  now" in the loader, set as each paused stack was woken. JSPI resumes a stack in a
  reaction to the promise it waited on, and other reactions can run between the loader's
  code and the stack's, so the loader's idea of "now" would be wrong exactly when two
  tasks take turns. The program keeps it instead, in three globals it saves before every
  call that can pause and puts back after.
- **An owner is made when it is first needed.** A call to the host at the start and end of
  every `async` call would be paid by all of them, and most start nothing. Each `async`
  body notes its caller's owner and starts with none; the first task started under it
  makes one.
- **Unwinding is a `return`.** Every reference in the generated code is nullable, so every
  function has a value it can return without reading anything; a cancelled task returns
  one through the path a `return` takes, which already releases `using` buffers. No
  WebAssembly exceptions, so nothing more is asked of a host than JSPI.
- **`main` before an `int Main`** gives an `int`, and its builder had thought it gave
  nothing: leaving it early failed to validate, found by the first program tried.
- **The corpus learned `//@ error:`**, beside `//@ panic:`, for a program the host ends
  with an error that isn't a panic: one that awaited a task whose owner had finished.
- **`Task.All` and `Task.Race` are helpers the program carries**, one for each type of task
  they wait for, called as an `async` function is: a plain call when awaited where it is
  made, a task otherwise. The host holds the group: tasks added in order, which finishes
  next, what it produced, and cancelling the rest. Each task tells its group when it
  finishes, so waiting for the next costs the same for a batch of five or five thousand.
- **A pausing call always pauses.** The loader's first version let a call with nothing to
  wait for return at once, on the belief that JSPI then wouldn't pause; a two-import
  module showed Node pausing anyway. So every such call counts as a pause in the loader's
  test for a task that panicked, and a task counts as finished the moment its own stack
  says so: an owner closing right after a task that finished without pausing would
  otherwise have cancelled it.
- **Decision 0041 caught two panics of mine.** The test that reads the generator for panics
  failed: `max: 0` panicked, and a bad argument with a harmless answer must get it, so
  below 1 is now 1; and `Task.Race` of no tasks has no harmless answer, so it panics as
  `xs[0]` of an empty list does and joins the position panics. Decision 0059, written the
  same day and not yet published, says so in place of what it first said.
- **The fuzzer's seed 19** printed a list of functions, `Console.Print([Depth])`: the
  checker refused a function or a task printed on its own, and nothing that held one.
  Now a list, an Option, a tuple, or a record or enum case with one in a field is refused
  too, saying what it holds. A class prints as its name and a type with its own
  `ToString` chooses its text, so neither is.
- **And seed 20 found `None` as a new name.** `5 is None` passed and was always true: a
  bare name in a pattern that isn't a case binds the value, and on anything but an Option
  `None` isn't a case. It is the language's own name, so it is never a binding now; on
  something that isn't an Option it is the error `Some(x)` there already gave.

## 2026-12-07: streams (decision 0060)

- **Three questions first**, decision 0047 having settled the rest: whether a second loop
  continues or starts again, what a stream gives after its loop was left early, and
  whether `Select` with a function that starts a task is a stream of tasks. The
  maintainer chose one run per stream, "ended" after leaving, and a `Select` that awaits.
- **A producer is two functions.** An `async Stream<T>` function compiles to a maker,
  which packs its arguments into a stream and runs nothing, and a body, which the
  producer runs on its own stack. Every way of calling it, directly, as a method, through
  an interface or as a function value, calls the maker, so none of them needed to know.
- **Leaving a loop closes its stream by the path `using` already had.** The loop's stream
  goes in the same list as a scoped buffer, registered after the loop's `break` label, so
  `break`, `return`, `?` and unwinding close it and `continue` doesn't. Run to its end, it
  is taken off the list with nothing to close.
- **`Where`, `Select` and `Take` are producers the program carries**, one for each type,
  pulling from the stream they were made from and closing it on every way out.
- **`Stream` stopped being an undescribed library name.** It was one of the opaque types
  the checker accepts anywhere; it is a type of the language's own now, beside `Task`.
- **`yield` became a keyword**, in the lexer, chapter 1 and all five editor grammars, and
  tree-sitter's parser was generated again with a rule for it.
- **No gap is left that names Phase 4.** The test that `cairn test` skips a file with one
  used `await foreach`; nothing a checked program can reach names Phase 4 now, so the
  rule is held by a unit test of its own words instead.
- **The cancelled message** says "a task or a stream", since asking a stream whose owner
  has finished ends the program the same way.
- **The fuzzer, on seed 23,** read a stream's member as a property, `names.Count`: the
  checker's rule for a missing member covered every collection but streams, and the
  builder then had nothing to say. A stream has methods and nothing else, so reading any
  of its members is an error now, saying to call it when it is a method.

## 2026-12-07: milestone 5's review

- **An independent agent reviewed the milestone**, read-only, with programs it ran. Its
  verdict: what the decisions promise held in every case it tried. Fifteen findings, all
  fixed, each with a corpus program.
- **The stack overflow was the engine's.** About 1,300 tasks started before the starter
  paused overflowed Node's stack. A module of three functions, an export calling an
  import that starts another `promising` export, did the same with no Cairn in it: each
  stack started holds some of the engine's until the one starting them pauses. The first
  fix counted starts in the loader and reset the count at any pause, which failed for a
  `Task.All` whose tasks each paused once: their pauses reset the count of the stack that
  started them. The count is the stack's own now, a fourth global saved around every
  pause, and at 256 the stack pauses for a moment. Chapter 4 says that this is one more
  place two tasks can take turns.
- **A producer is one declared `async Stream<T>`.** The builder asked the type after
  substitution, so `async T Id<T>(T x)` given a stream became a producer and gave nothing.
- **Two loops on one stream** hung: the second asker found the producer running and no
  way to resume it. Askers queue now, and an item meant for one that was cancelled goes to
  the next.
- **What a function hands back** was only searched for `Task`, so streams, and tasks in a
  record's field or in a stream's items, were cancelled when it returned. Decision 0047's
  "anywhere in it" now goes through fields, and a producer hands on what its items hold.
- **Smaller ones**: a module that made a stream and never pulled one couldn't start
  (`task_done` was given only to modules that wait); `Task.All` of an empty list crashed
  a module that started no task (every import that pauses now counts as waiting); a
  producer that panicked during a task's first run let the starter run on; `==` on a
  record, list, tuple or Option holding a task passed the checker; a producer written
  `=> F();` threw its value away; `Task.All` as a value; `max:` given twice; `await await`
  didn't parse; and a program where every task waited for another ended with Node's own
  warning instead of a Cairn message.
- **Docs**: chapter 7's hosts section still spoke of streams to come, and "a second loop
  continues where the first stopped" could never be seen, since a loop stops only when
  its stream has ended. Chapter 4 says what does happen. The host test now holds a refusal
  to exit code 2 and runs two `async` programs that never pause on Node 22.


## 2026-12-07: the `uses` check (milestone 6, first piece; decision 0061)

- **Attempt.** Build what decision 0048 designed: `cairn check` holds every call to its
  caller's `uses` clause, a parameter whose function type has no clause is borrowed, an
  implementation uses no more than its interface, tests are given four capabilities.
- **Where the capabilities live.** A function type gained a third part, what it uses.
  The first run of the tests after that built closures of two different Wasm types for
  one `Func<int>`: the code generator names a closure's type after the function type, and
  a generic function's copies after its type arguments. Rather than strip capabilities
  at every one of those places, the type's equality and hash ignore them, and the check
  compares them itself where the rule says to (`Caps::same`, `Caps::within`).
- **Two things decision 0048 had wrong.** It kept C0260 for these errors, and milestone 5
  had given C0260 to `yield`: the errors are C0261 to C0268. And it said no program that
  compiled would stop compiling. Fifty-one corpus programs wrote `uses Console`, which
  was never a capability, and `Compose` in `run/closures.crn` returned a lambda that
  called two borrowed functions. All fifty-two were changed; none was right before.
- **What the library uses.** Nothing declares that `Http.Get` uses `Net`: the standard
  library's namespaces are names the compiler knows, not Cairn files. A table in
  `check/uses.rs` says it until Phase 5. A method of a value one of them gave back
  (`response.Json<Repo>()`) can't be charged, since the value has no type yet; such a call
  is charged nothing and silences the "declared and not used" warning for its body.
- **Dead end: one error per call.** A body missing two capabilities got two fixes that
  wrote at the same place, and `cairn fix` joined them into `uses Net uses Llm`. Only the
  first error in a body carries the fix now; the next run offers the next.
- **Dead end: the same error twice.** `() => f` for a borrowed `f` was reported at `f`
  and again at the lambda, since any mention marked the lambda as borrowed. Only a
  mention that is allowed (a call, or passing it on) marks it.
- **A list of functions.** `[() => 1, Now]` was refused: the second item was held to the
  first one's type. Items of a list nobody gave a type now join as the branches of an
  `if` do, and the list needs what any item does.
- **Decided, the stricter way each time**, since a check that later accepts more breaks
  no program: a property, a constructor and a field's value use nothing (C0268); a
  constructor's parameters are kept; a local function can't use a borrowed function;
  tests refuse `Env` and `Spawn` too, which chapter 3 hadn't named.
- **The fix for a kept function** writes `uses Nothing` on the parameter's type, once for
  each parameter, so that two errors about one parameter don't write it twice.
- **No runnable leaf yet.** Nothing a program can run uses a capability until `Std.Time`
  and `extern` exist, and a function that declares `Clock` and calls nothing gets the
  unused warning. `run/uses.crn` gets its capabilities from interfaces instead: a method
  declared `uses Db.Read`, implemented by a class that uses nothing, which is also how a
  test double is written.
- **Dead end: `Allow(Fs)` on example 10.** The table charged `Dataset.Csv` with `Fs`, the
  example's evals failed C0267, and the first answer was to give them `[Allow(Fs)]`.
  Chapter 5 already says an eval's dataset is read by the runner and needs no `Fs`. The
  example went back as it was; `Dataset` needs nothing in a test or an eval and `Fs`
  anywhere else.
- **A project.** `projects/C0261-uses-across-files` holds the check across files: a
  borrowed parameter and a kept one declared in one file and used from another, a
  constant whose value reads a store (C0268), and a test given `Db`.
- **`cairn mcp`'s `run`** refused a snippet by reading its clauses; a snippet whose
  statements call a function that uses `Net` without a `uses` line now comes back with
  C0261 first. Its test says both.
- **A hole found by probing: `ToString`.** `string ToString() uses Db.Read` passed, and
  so did `$"{tag}"` in a function with no clause: interpolation calls the method and
  nothing charged it. The same for `CompareTo` under `a < b`. Both are methods the
  language calls itself, so they use nothing now, and a clause on one is C0268.
- **A gap left open: `extend int`.** A method an `extend` block adds to a standard type
  isn't resolved by the checker (a known gap since Phase 2), so a call to one is charged
  nothing. The build refuses every such call with C0301, so no running program gets
  through. `valid/uses-extend-standard-type.crn` holds it: the day those calls compile,
  that program stops being "valid" and the test fails.
- **Not built by this.** The module's own list of capabilities and what a host grants.
  They come with `extern`.

## 2026-12-07: `extend` on a type the program didn't declare (decision 0062)

The `uses` check's first full fuzz run: seeds 27 and 29 clean, seed 28 one break.

- **The break.** "A program with no errors builds", from a changed copy of the program
  that held the `extend int` gap: the fuzzer deleted `Via` from the block and kept
  `3.Via(...) ?? ...`, and the check passed. Since Phase 2, any `extend` of a standard
  type set one flag, and with it set the checker asked nothing about members of numbers,
  strings, lists, options or tuples anywhere in the program. No corpus program had such a
  block until the one that pinned the gap, so the fuzzer had never seen it.
- **Three ways out.** Take the pin program out of the corpus (hides it), add the refusal
  to the fuzzer's list of known gaps (the rule is that the list doesn't grow), or build
  the feature. The first two leave a `uses` check that a method on `int` walks around.
- **Built.** The symbol table keeps what each such block adds, by the type written. A
  call finds it after the language's own members, and goes through the same code as any
  call to a declared function, so arguments, defaults, generics and the `uses` clause are
  checked with nothing new. The code generator's methods were already keyed by type, so
  it needed a place to find the block's syntax and four lookups. The flag is gone.
- **Any type that can be written**: `extend int?` and `extend (int, int)` had been read
  and dropped (only a name was looked at). They work the same way now.
- **Can't replace a member** (C0211). The language's own would win a call anyway, since
  it is looked up first; saying so at the declaration beats a method nobody can reach.
- **Dead end: bare sibling names.** Inside `extend int`, `Twice()` for `this.Twice()`
  needs the fourteen places that find a bare name through the name of the enclosing
  type. Left as C0202 with a fix that writes `this.`.
- **A message while there.** `order.Total` with no call said "this type (here `Order`)
  can't be compiled"; it says "a method used as a value" now, for these and for a
  program's own types.
- **The pin program** moved from `valid/` to `errors/C0261-uses-through-extend.crn`, as
  its own comment said it would the day these calls compiled.
- **Rename followed.** `cairn`'s editor support found a member's uses by the name of the
  type before the dot, so renaming `Twice` in `extend int` left `3.Twice()` behind. The
  rename test caught it on the new corpus program. These members go by the type as
  written (`int`, `List<int>`) now, at the declaration and at each use.
- **Seed 31, an older bug.** `Err(-1)` left as a statement got no C0234 and failed to
  build. A negative literal is checked as one number, and the `1` under the minus had no
  type recorded, which reads as "a part nothing could type", and C0234 stays quiet for
  those. Recorded now; `errors/C0234-open-negative-literal.crn` holds it. Nothing to do
  with `uses` or `extend`: a seed nobody had run.

## 2026-12-07: what a run is granted (decision 0063)

- **Asked.** Milestone 6's next piece is `extern`, the first code that reaches outside
  the program. Two questions came first: what `cairn run` grants a program that declares
  `uses Net`, and where it finds a JavaScript module an `extern` names. Both were put to
  the maintainer with options.
- **Decided.** Nothing is granted unless the host says so (`--grant`, or `[run] grant`
  in `cairn.toml`), and modules come from a `[modules]` table in the manifest. The record
  is 0063.
- **Built.** The compiler writes what a module declares into a `cairn.uses` section: the
  entry file's `uses` line, `Main`'s clause, exported functions' clauses, with `Db.Read`
  dropped when `Db` is there. The loader reads it beside `cairn.needs` and refuses before
  anything runs (`CairnHostError` with `missing`, exit code 2 from `run()`), and `run()`
  reads `--grant` from the command line. `cairn run` checks first so it can name the
  command, and in a project the manifest's line as it would be.
- **Tests.** The test module lists what its tests allow themselves, so the runner, as
  the host, grants all of it and decides test by test: a test whose `[Allow]` isn't
  granted gets a `skip` row without running. It is named, counted in the summary with
  the flag, `"not_run"` in JSON, and doesn't fail the run. The four stand-ins
  (`Clock`, `Random`, `Llm`, `Db`) are left out of what a test asks for, so
  `[Allow(Db.Read)]` needs no grant.
- **What broke.** The corpus ran `run/uses.crn` (which declares `Db, Clock`) with no
  grants, so it would have been refused: the corpus gained `//@ grant:`, and
  `run/uses-not-granted.crn` holds the refusal. `scripts/test-hosts.mjs` passes grants
  to every host now and runs `uses` twice on each, granted and not.
- **Wording.** `cairn test` already says "skipped" of files a later phase brings, so
  these are "not run", with the capability and the flag that would run them.
- **Left.** `[modules]` and `--module` come with `extern` itself; `cairn build` doesn't
  compare a project's `[run]` list with the program (open in the record).

## 2026-12-07: memory at scale (decision 0064)

- **Asked.** The maintainer: Rust has no garbage collector and services move to it for
  what a collector costs at scale; should Cairn line up with it?
- **Found.** Cairn can't tune the collector, which is the engine's (decision 0003). Its
  heaviest data already skips it: buffers are freed at the end of their block (0023).
  Nothing measures a server under load yet, and the only Rust numbers are decision
  0027's first run, where Rust took a quarter to 60% of Cairn's time on computation.
- **Decided.** Keep the collector; build a server benchmark against native Rust with
  `Http.Serve` in milestone 6; bar 2× on the slowest 1% of requests and peak memory.
  The maintainer leaned toward 1.5×, asked why 2×, and chose 2× once the reason was
  put: Cairn's computation is already 1.7 to 4 times Rust's for reasons that aren't the
  collector, so a stricter bar could send the work to the wrong fix.
- **Not checked yet.** Whether `wasm-opt -O3` already removes records that never leave
  their function (Binaryen's `heap2local`): `wasm-opt` isn't installed on this machine,
  so the check is left for where it is (CI), as the record says.

## 2026-12-07: lessons from Rust's adoption (decision 0065)

- **Read.** A video the maintainer sent (Fireship's Code Report of 7 December 2026, on
  Laravel rebuilt in Rust with agents). A plain fetch of the page returned only its
  title; the built-in browser's transcript panel gave the automatic transcript, which
  misspells names, so its numbers are recorded as the video's claims, unchecked.
- **Found.** Its argument, that agents writing code make Rust's difficulty irrelevant, is
  the strongest one against Cairn's line. Its other points matched Cairn's own designs:
  compile-time SQL with bound parameters is decision 0043; a boundary that cost more
  than Rust saved is what decision 0049's copying could become.
- **Decided.** Five lessons, all chosen by the maintainer: Rust in the model benchmark,
  a fuller server report, timing every boundary as it is built, a framework that
  refuses an endpoint without a "who may call this", and security copy with a sourced
  figure. The curl figure stays out until it is read at its source.

## 2026-12-07: twelve ideas from C++ (decision 0066)

- **Asked.** An independent research agent, read-only, on what C++ can give Cairn
  beyond what it had already taken. Its report is kept in `docs/research/` as report C,
  with a row for each proposal.
- **Checked.** Three of its claims, on the compiler: misspelt attributes check clean,
  `s.Trim();` gets no warning, and a list grows in its own `foreach`. All held. A probe
  of evaluation order found it left to right, and `box.N += Grow(box)` reads `box.N`
  before `Grow` runs (so `Grow`'s own write is lost), which is what chapter 1 now says.
- **Decided.** The maintainer adopted all twelve, and agreed to build six small ones
  now: unknown attributes as errors, thrown-away pure results and `[MustUse]`,
  evaluation order in the spec, `MapErr`, and warnings for a list changed in its own
  loop and for `"n = " + 5` (a warning, not the report's error, so nothing stops
  building). The rest are placed in Phases 4 to 8.
- **Also started.** A second agent on PHP and Laravel, asked the same way.

## 2026-12-07: fourteen ideas from PHP and Laravel (decision 0067)

- **Asked.** A second independent agent, read-only, on PHP and Laravel, prompted by the
  Laravel-in-Rust video. Its report is research report D.
- **Checked.** Its worst finding, on the compiler: a record implementing
  `Price(int cents, int qty)` as `Price(int qty, int cents)` checks clean, and
  `Price(cents: 5, qty: 2)` gives 25 through the interface and 52 on the record.
- **Decided.** The maintainer adopted all fourteen as recommended. The parameter-name
  rule is built now with decision 0066's batch, and `"n = " + 5` becomes an error rather
  than 0066's warning: two reports argued for it, and `"x" + 1 + 2` against
  `1 + 2 + "x"` shows a warning doesn't make it safe. 0066's status line says so; the
  record itself is unchanged.
- **Next.** Build the seven: unknown attributes, thrown-away pure results and
  `[MustUse]`, `MapErr`, a list changed in its own loop, string `+`, parameter names,
  and the evaluation-order corpus program.

## 2026-12-07: the seven small fixes from C++ and PHP (decisions 0066 and 0067)

- **Built.** C0290 (`+` between a string and anything else, an error with a certain fix
  to interpolation where both sides fit in one), C0291 (an implementation's parameter
  names), C0292 (an attribute Cairn doesn't know, with the nearest name), C0293 (a value
  thrown away from something that changes nothing, and `[MustUse]`), C0294 (a list
  changed inside its own `foreach`), `MapErr`, and a corpus program for the order of
  evaluation. C0290 to C0294 sit after the bindings' C0270s, leaving those room.
- **C0291's fix.** Renaming the declaration alone would break the body, so the fix is
  made after the whole file is checked, from the record of every local's uses: each
  parameter and every use of it, named arguments at calls included. So each call keeps
  its meaning: in the corpus program, `Flat(1).Price(qty: 2, cents: 5)` is left as a call
  that still gives 52, now written so that it says so. A swap is one fix; the fix is left
  out when a new name is already a name inside the method.
- **What broke.** The editor's rename test: renaming a parameter that an interface
  shares now broke the program (C0291), so the rename refused. An editor's rename of
  such a parameter now renames the interface's and every implementation's in the file.
  A trace showed an interface's parameter in a method with no body isn't a local, so its
  declaration is added by hand. Across files it still refuses, which is safe.
- **What else changed.** Nothing outside the corpus used `+` with a number. Four corpus
  programs, the `constants` project (whose constant and runtime joins it compares) and
  `C0241-outside-entry` now use interpolation; the old `C0204-function-joined` became
  `C0290-joined-not-string`. `run/lists-nested` grows a list in its loop on purpose
  (decision 0018), so its expected output now has the C0294 warning.

## 2026-12-07: what JavaScript's and Python's security history teaches (decision 0068)

- **Asked.** Two more independent agents, read-only: one on JavaScript, Node and npm,
  one on Python, PyPI and the AI-agent frameworks, each asked for vulnerabilities and to
  try them on Cairn. Their reports are research E and F.
- **Checked.** Four findings, on the compiler: `Object.prototype.grant = ["Db","Clock"]`
  made the loader run `run/uses.crn` with nothing granted; `double.Parse`'s pattern took
  1.8 s on 20,000 digits and a letter; lambdas made in `for (var i ...)` all gave 3; and
  doubling string constants doubled `cairn check`'s memory with each line (337 MB at 22).
- **Fixed.** The loader copies only its own options into an object with no prototype,
  validates the grant list, and gives its import objects no prototype. The pattern is
  `(?:\d+(?:\.\d*)?|\.\d+)`, the same strings in linear time. A constant's text is
  capped at 65,536 bytes (C0244); the thirty-line project now stops at `L13` in 0.02 s.
  A `for` loop's captured variable gets a fresh box, holding the same value, before
  each step, which is Go's rule: a lambda keeps its turn's value and a change in the body
  still reaches the step.
- **CI.** `--ignore-scripts` everywhere npm installs, with `npm rebuild` for the two
  packages whose scripts are needed: `tree-sitter-cli` (its binary) and
  `@vscode/vsce-sign`. A blanket switch would have broken the editors' tests.
- **Decided for later.** The `extern` boundary's rules, built next in milestone 6, and
  the rest in Phases 5 to 8, all in the record.
- **Fuzz seed 36, an older bug.** A lambda kept in a local, called with type arguments
  (`at<(int, int)>()`), checked clean, its missing argument unnoticed, and the build
  failed with an internal error. The checker said nothing because a function value
  skipped the "takes no type arguments" error. It is C0205 now, with
  `errors/C0205-lambda-type-arguments.crn`. The pushed tip had the same bug; nothing in
  today's changes caused it. Seed 37 was clean.

## 2026-12-07: `extern`, first cut (decision 0069)

- **Found.** An `extern` was parsed and then ignored: calling one said "unknown name",
  and the code generator refused it. `[Js("x", module: "m")]` was C0111, because
  `module` is a reserved word; a label declares nothing, so labels may be reserved words.
- **Built, checker.** Externs collected as functions (so `uses` is charged at each call),
  `[Js(...)]` read in `check/externs.rs`, and C0270 to C0275 checked per file. C0276, a
  module the manifest doesn't list, is checked by the database, which now holds the
  project's `[modules]` names in its `Layout`, so the language server sees it too.
- **Built, crossing.** Each binding is an import `js:<module>` / its full name, with a
  generated body that passes its arguments through. A `cairn.externs` section (tabs:
  import, module, JavaScript name, parameter kinds, result kind) tells the loader what to
  check. The loader's `bindExterns` fills a namespace only for a module handed over,
  reads exports and globals through own properties, checks results with `typeof` and
  ranges only, and panics with the binding's name on a wrong value or an exception.
- **Tried.** `Math.hypot`, `Number.isInteger`, `parseInt` as globals under `Ffi`; a
  module from a file with `--module`; a project with `[modules]`. `parseInt("x")` as an
  `int` panics where JavaScript would have coerced; an export returning `"5"` for an
  `int` panics rather than giving 5.
- **Left.** Everything but scalar types, `async extern`, members, `JsValue` and npm
  packages: refused with C0301 naming each, and listed as known gaps for the fuzzer.

## 2026-12-07: `extern`, second cut (decision 0070)

- **Problem.** A Wasm GC struct can't be read from JavaScript, and a JavaScript object
  can't be read from Wasm, so compound values need taking apart and building on each side.
- **Chosen.** A plain form between module and loader (arrays of fields in order, case
  numbers, `undefined` for `None`, `[tag, value]` for a `Result`), with `Member::ToJs`
  and `Member::FromJs` generated per type in `codegen/externs.rs` from fourteen imports.
  The loader converts the plain form to chapter 7's shapes from JSON descriptors in
  `cairn.externs` (the section's format changed from the first cut's tabs to JSON lines).
- **Kept from 0068.** One read per property into a fresh array, `Object.hasOwn` only,
  `defineProperty` rather than assignment, loops rather than `Array.prototype` methods,
  depth 64 and a million items. `crates/cairn/tests/bindings.rs` pollutes
  `Object.prototype.Coupon` and returns a getter that answers 7 then "seven": the coupon
  is `None`, the getter is read once, and Cairn gets 7.
- **JsError.** A built-in record, defined unless the program has its own; its constructor
  had no syntax to build from, so the generator makes it directly (the first try was an
  internal error, "no code was generated").
- **Slips.** The CLI still read the first cut's tab format, so it handed nothing over
  and the loader said every module was missing; `codegen::extern_modules` now reads the
  JSON. Inserting `mod externs;` took `pub` off `mod lines;`. Engines word `SyntaxError`
  differently, so the corpus prints only the error's name.
- **Fuzzer, seed 42.** A break older than this cut:
  `let folded: int? = [1].Fold(None, (acc, x) => ... acc.Count)` checked clean and then
  couldn't be built. `U` is first worked out from `None`, so `acc` is checked as an
  Option of a type not yet known, and a member of one was let through with no error. The
  `let`'s type settles `U` afterwards, but only the lambda's type is compared again, not
  its body. An Option has no `Count` whatever is inside it, so C0203 now says so, naming
  it "an optional value" while its type isn't known
  (`errors/C0203-fold-accumulator-member`).

## 2026-12-07: 🐸 Kermitted, with no exceptions

- **What happened.** The maintainer found a commit header without `🐸 Kermitted`:
  Dependabot's `chore: Bump the npm group ...` (PR 34). Looking for every other way in
  found three more: GitHub's `Merge pull request #N` commits, a merge made here with
  `git merge -m` (`chore: merge main (v0.0.50) back into phase-4`), which the hook left
  alone by design, and `git config cairn.header ""`, which turned it off.
- **Decided.** It is a rule, not a default: every commit's subject and every pull
  request's title starts with `🐸 Kermitted`, merges, squashes, amends, reverts and
  Dependabot's included, and nothing changes or drops it.
- **Built.** `scripts/kermit.sh` spells it once. `prepare-commit-msg` adds it to every
  commit; a new `commit-msg` hook puts it back if it was taken out in the editor (a
  subject that is the header alone is taken out instead, so git still refuses an empty
  message: the first try committed one). The pre-push hook refuses any commit not yet on
  a remote without it, and the `headers` workflow refuses a pull request whose title or
  any commit lacks it. Dependabot's prefix is `🐸 Kermitted chore`, which takes effect
  once it reaches `main`.
- **Left.** GitHub writes its own merge commits; a repository setting can make them the
  pull request's title, and that is the maintainer's to change. Commits already on `main`
  stay as they are.

## 2026-12-07: hello world over its size budget, from the loader's comments

- **What happened.** `scripts/check.sh` stopped the second `extern` cut: hello world, as
  `cairn build --release` writes it, was 55,768 bytes against decision 0007's ceiling of
  51,200 (15,720 with Brotli, under its 20,480). The `.wasm` is 486 bytes; the rest is the
  loader, copied whole with its comments, which grew from 39.6 KB at milestone 5's merge
  to 48.2 KB with the first cut and 55.3 KB with the second.
- **Decided.** The loader ships without its comment lines and blank lines, keeping its
  first line, for every caller: `cairn build`, `cairn run` and `test`, the playground and
  the test suites, so what is tested is what ships. Hello world is 39,299 bytes. No string
  or template literal in the loader spans lines, so dropping whole lines is safe, and a
  test holds the loader to that.
- **Slip.** Checking the pull request's branch in a second worktree with the build folder
  shared built `phase-4`'s CLI against `main`'s compiler library: twelve errors that
  weren't real. The folder isn't shared any more.

## 2026-12-08: Dependabot's two red pull requests

- **What happened.** Once Dependabot's titles started with `🐸 Kermitted`, two of its
  pull requests were still red, as they had been before. #50 (wasm-encoder and wasmparser
  0.263 to 0.264) failed the journal check: it changes `crates/cairn-compiler/Cargo.toml`,
  and a bot can't write a journal entry. #34 (tree-sitter-cli 0.25.10 to 0.27.2,
  vscode-textmate, vscode-languageclient 9 to 12, @vscode/test-electron and @vscode/vsce)
  failed the editors job: the new tree-sitter generates a different `parser.c`, and the
  job stopped there, so the extension had never been run on the new client.
- **Decided.** The journal check passes a commit when all it changes in the watched paths
  is the version of a dependency in a `Cargo.toml`, whoever makes it; a dependency added,
  removed or given features still needs an entry (it says so of `a3813b6`, which added
  them). Both bumps are taken into one pull request with the parser regenerated, so
  Dependabot closes its own two once they are in `main`.
- **Found.** vscode-languageclient 12 needs VS Code 1.91 or later, so the extension's
  `engines` is `^1.91.0` (from `^1.82.0`). The grammar's tests pass on the new parser, all
  204 programs parse, and the extension packages; the run inside VS Code is CI's.

## 2026-12-08: `extern`, third cut (decision 0071)

- **Split.** What was left of chapter 7's table is two kinds of thing: values (maps, sets,
  enums with data, generic records, `Bytes`) and handles (functions, `async extern`,
  `extern class`, `JsValue`), which need an `externref` held by Cairn and questions of
  their own. This cut is the values; the handles are the fourth.
- **Built.** Descriptors for each (`{"map":[K,V],"keyed":bool}`, `{"set":K,...}`,
  `"bytes"`, and an enum's `data`), and plain forms built from what 0070 had: a map as
  `[keys, values]` from its own `Keys` and `Values`, rebuilt with `Put`; an enum with data
  as `[case, ...fields]`; `Bytes` as itself, copied by the loader through the buffer
  functions the module exports. A generic record needed only its key: `Box<int>` and
  `Box<string>` are described apart.
- **The loader.** A `Map`, a `Set` or a `Uint8Array` is known by the engine's getters
  taken at load, and read with the built-ins taken then. Writing it found that the second
  cut destructured descriptors (`const [name, fd] = ...`), which runs the array iterator a
  binding can replace: everything is read by index now, and `slice`, which asks an array
  for its `constructor`, is replaced by a `set` into a new array.
- **The hostile test.** Its first run said 7 calls of replaced built-ins. Two were the
  test's own (a `Set` built after the iterator was replaced, and a restore written with
  `for...of`); the other five were Node loading its crypto code while the program drew the
  hash seed for its first map key. With the seed drawn first, and counting stopped by a
  second binding, the count is 0.
- **Messages.** "gave a object" is "gave an object" (and "an array"), a duplicate is "a key
  it already gave", and a pair that isn't one names the pair's type.
- **Workerd.** The corpus program first went to JavaScript and back through
  `structuredClone`, and workerd refused to start it: there `structuredClone` is on the
  global object's prototype, and a binding reaches only the global's own properties
  (decision 0069). The program uses `Object.freeze`, which hands back what it was given;
  the rule is left open in 0071 for the fourth cut.
- **Fuzzer, seed 43.** Seed 43 was clean this morning; with one more program in the corpus
  it made others, and found `Box([], Some(()))`: `T` inferred as `void` from inside
  `Some(())`, so `List<T> Items` was a `List<void>` the code generator can't build. The
  checker refused `()` passed straight in, and a written `List<void>`, but not this. A
  generic call now refuses a parameter that would hold `void` once its type parameters are
  inferred, as a written one is (`errors/C0204-void-inside-argument`); a `Result<void, E>`
  and a function that returns nothing still pass.

## 2026-12-08: four researches, G to J

- **Asked.** The maintainer asked what Cairn should learn from GraphQL, from Redis and
  Memcached, from logging practice (Datadog included), and from Lean. Four independent
  agents, read-only, ran in parallel, each told to search without naming the project.
- **Kept.** Each report is in `docs/research/` as handed back (report I with the path of
  the compiler it ran shortened, since it named a home folder), with 48 proposals in the
  index, each "To validate".
- **Checked the day they came back, and held:** a function with no `uses` kept answers in
  a top-level `Map` and gave Bob the one written for Alice, though chapter 3 calls such a
  function pure (H); a misspelt `"dryRun": true` decoded as `DryRun: None`, and of two
  equal keys the last won (G); a newline in a printed value wrote a forged second line,
  and U+2028 passed raw inside a printed record (I); `[Range(1, 5)]` on a field let
  `Review(9, ...)` build (J).

## 2026-12-08: research G to J adopted (decisions 0072 to 0074)

- **Decided.** The maintainer adopted all 48 proposals. Three records, one for each kind of
  thing: 0072 for serving, state and caches (reports G and H), 0073 for logging (I), 0074
  for what Lean teaches (J). Two older rows were answered on the way: A-M1 (typed context
  for tools) by G-4, and A-M7 (record invariants for model output) by J-5.
- **Changed now in the spec.** Chapter 3's purity rule: a function that reaches a top-level
  value that changes is not pure, and a handler, durable function or tool refuses one that
  keeps state. Chapter 4's panic rule: a panic ends its own request. Chapter 7 gains
  serving's defaults (loopback, limits before identity, strict JSON bodies, cross-site
  writes refused, `no-store`, no internals in a response, connections never reused after a
  cancelled call) and a section on logs. `docs/stdlib.md` lists `Log`, `Std.Kv`,
  `Patch<T>` and `Page<T>`.
- **Moved.** `fuzz` blocks from Phase 7 to Phase 5, ahead of contracts.

## 2026-12-08: milestone 6's first adopted items, batch one

- **Printing.** A string inside a printed value escapes the C1 controls and U+2028 and
  U+2029 as well (decision 0073), in the loader's one rule; `run/print-control-characters`.
- **C0295, a tool that keeps state** (decision 0072). `check/state.rs` records, as names
  resolve, which entry-file functions and methods touch a top-level value (a write to a
  `var`, or any use of one whose type can change) and which they mention; a `[Tool]` that
  reaches one by a chain of calls is an error naming the chain. Only the entry file has
  values that live between calls, so one file's check sees the whole graph. A handler and a
  `[Durable]` function use the same answer when each is built. Reading a `var` that never
  changes in a function stays legal, as the decision words it.
- **Holes** (decision 0074): the JSON gains `locals`, `definitions` (one-line declarations
  of the types involved) and `in` (the enclosing signature with its `uses`), and `nearby`
  offers `xs.Count` and `name.Length`, which decision 0031 promised and the hole had never
  given. `type_at`'s expected type waits for batch two.
- **The spec's code blocks** (decision 0074). 37 blocks; 11 checked as written. Reading `...`
  as `todo();` fixed two. Of the rest: the guide's `let x: int = "hello";` shows an error on
  purpose (`expect: C0204`); chapter 7's serving example wrote `async request => ...`, which
  isn't Cairn (a lambda is async if it awaits), and is fixed; nine use what isn't built
  (`Http.Serve`, `Log`, the AI library, `Std.Db`); fourteen are fragments assuming a name.
  Those 23 carry `<!-- unchecked: why -->`, and the check fails when one starts checking,
  so the list only shrinks; preludes for the fragments are the next step. The site's reader
  drops Markdown comments so the markers never show.
- **Fuzzer, seed 46.** The first run of the state check overflowed the checker's stack: to
  ask whether a top-level value can change, it looked into its type's fields, and a record
  can hold itself (`record Node(int Value, Node? Next)`). It now stops at a type it has
  already seen (`run/state-recursive-type`). The crash ended the fuzz process itself, so
  that seed's run printed nothing: a silent seed is a finding, not a pass.
- **Fuzzer, seed 46 again.** With the stack fixed, the seed found `Fold(None, ...)` with
  `acc?.Count`: seed 42's narrow fix covered `acc.Count` only. The general fix: when a
  generic method's seed is `None`, `[]` or `[:]`, the type expected of the call settles its
  `U` before the function is checked, so `acc` is checked as `int?` from the start
  (`errors/C0203-fold-accumulator-optional-member`). Seed 42's message now names `int?`
  where it said "an optional value".
- **Fuzzer, seed 46, a third time.** `let kept = Some(Point);` passed the checker: a `let`
  with no type refused a type's name as its whole value, not one inside it. It now looks
  inside (`errors/C0207-type-name-in-value`). Older than this work; the corpus programs
  added today changed what the seed generates.
- **A stack overflow in the tests, hidden by my own filter.** `check_errors` aborted on its
  9,000-call builder chain: the checker goes through `receiver`, `call_of`, `call`,
  `expr_inner`, `expr` and `value` once for each call, about 60 KB a level in a debug
  build, `expr_inner` 32 KB and `call_of` 24 KB of it, against the 512 MB the compiler
  gives itself. The hole's three new fields made every `Diagnostic` bigger, and a debug
  build gives each temporary its own slot. The hole is boxed now, and a 9,990-call chain,
  the longest the parser allows, checks. The earlier runs had "passed" because an abort
  prints neither "FAILED" nor "panicked"; the filter now looks for "overflowed" and
  "test failed" too.

## 2026-12-11: batch two, part one: type_at's expected type, `[Deprecated]` on the wire, `Patch<T>`

- **`type_at` says what is expected** (decision 0074). The checker records, beside each
  expression's type, the type the code around wanted of it, through a function of its own
  that is never inlined, so `expr`'s frame doesn't grow (batch one's lesson). `type_at`
  gives `expected` where it differs from what is written: `"name"` is a `string` where an
  `int` is expected.
- **`[Deprecated]` on a record's positional field, a parameter and an enum case**
  (decision 0072). A field's and a case's uses are found as references are; a parameter's
  are the calls that pass it, by name or in its place, found from the references to its
  function by a walk of the file's calls. An enum case couldn't carry an attribute at all:
  the parser looks past any attributes to see whether a case follows, the tree-sitter
  grammar does the same, and the token-based formatter needed nothing. C0254's corpus
  program marked a parameter to show a refusal; it marks a test now.
- **`Patch<T>`** (decision 0072): `Keep`, `Clear` or `Set(T Value)`, declared by the
  language unless a program has its own. The first plan, a type made by hand as `JsError`
  is, would have built `Patch.Set(Value: "B")` badly, since the code generator reads
  argument names from a declaration's source; so the code generator builds it from its
  one line of source, parsed once. Crossing to JavaScript, a property left out is `Keep`
  and `null` is `Clear`, both ways; a `Patch` of an option is C0274, since `Set(None)`
  would read as one of them.

## 2026-12-11: batch two, part two: `Log`

- **The checker** (decision 0073, items 1, 2, 4 to 6). `Log` is a standard module, as
  `Console` is, and uses nothing. Its message must be written at the call (C0296, with a
  guessed fix that wraps a name in `$"{...}"`), and each value in it must be a name or a
  chain of members (C0297), which names its attribute in snake case: `{order.CustomerId}`
  is `order.customer_id`. `Log.Inf` suggests `Info`, `Log.Warn` without a call and
  `Log(...)` are refused as `Console`'s are, and a declaration of one's own named `Log`
  hides it.
- **The code generator** writes each call as an event in a `cairn.logs` section, one JSON
  line each, its attributes described as an `extern`'s values are, so a record crosses as
  an index and plain values. A call asks the loader first whether its event is on, and
  only then works out its values, each once, into locals; the message is built from them.
  **Dead end:** the import was to be `Import::Log`, `cairn.log`, but `Math.Log` already
  has both names; it is `LogRecord`, `cairn.log_record`.
- **The loader** draws a record for a person on a terminal, writes a JSON line to stderr
  otherwise, and uses the console's four methods in a browser or a worker; `cairn test`
  keeps a test's records with what it printed. `CAIRN_LOG` sets levels, per namespace
  too, and `off`. Values are cut at 8,192 characters, 100 items and 8 levels, and marked;
  an event is written 100 times a second, then once in a hundred. **What happened:** a
  whole record logged as `{order}` kept its fields as written (`CustomerId`) while
  `{order.CustomerId}` became `customer_id`; the loader now names a record's fields by
  the compiler's rule, and a test holds the two `snake` functions to the same answers
  (they disagreed on a digit before a capital). An enum given as `error:` came out as
  JSON; the code generator now sends its printed text beside its value, and the loader
  takes `error.kind` from the case. The message itself was never cut, only its values;
  it is now.
- **Sampling by the clock's second made a test flaky by design:** 300 records that
  straddle a second's edge would pass 200. The window now starts at an event's first
  record.
- **The run corpus refuses anything on stderr**, which logs now use; the corpus runner
  sets `CAIRN_LOG=off`, and `tests/host/log-records.mjs` holds the records to their
  format instead. The run program that logs runs on six hosts, unchanged.
- **The package's name and version** reach the code generator for `service` and
  `version`: `cairn.toml`'s `version` is read now, and a `Layout` carries both.
- **Deferred to milestone 7**, as planned: `Log.With`, request ids and trace context, the
  panic's `FATAL` record, `[log] release`, `--emit logs`, and records beside output in
  `cairn mcp`'s `run`.

## 2026-12-11: research K (breadcrumbs) and L (zero-knowledge proofs)

- **Asked.** Mid-way through `Log`, the maintainer asked for research on breadcrumbs "like
  Angular, or any framework or language that does it better", and then on whether
  zero-knowledge proofs belong in Cairn in any capacity. Each went to an independent,
  read-only agent, as reports A to J did; `Log` went on meanwhile.
- **What came back.** K says navigation crumbs wait for the framework, and that Cairn's
  real version is the crash trail Sentry calls breadcrumbs, kept by the host and holding
  names and numbers only. L says Cairn should check proofs others make (an age credential,
  some day a provider's proof of inference) and never prove anything itself, with signed
  run receipts and P-256 verification as the near-term pieces. Twelve rows are "To
  validate" in `docs/research/README.md`.
- **Side findings, checked and held, not yet fixed:** a record field named after its own
  type (`record Line(Product Product, int Qty)`) hides the type's constructor inside the
  record's methods (C0207, no fix), where C# allows both; `Some(Home())` returned as a
  `Place?` checks but is C0301 when built; `uses Nothing` on an `extern` reports C0262
  twice. The roadmap's Phase 4 card lists HMAC and HKDF among `Std.Crypto`'s keyless parts,
  which decision 0036 puts in Phase 5.

## 2026-12-12: the loader leaves out the logs of a module that never logs

- **What happened.** `scripts/check.sh` failed after `Log` was committed: hello world was
  53,997 bytes against decision 0007's 51,200 (13,776 against 20,480 with Brotli), since
  every module's loader now carried the logs' sinks, levels, escapes and limits.
- **Decided.** The loader's logs sit between `// @region logs` and `// @end logs`, and
  `cairn build` writes a loader without them, with a one-line stub, for a module with no
  `cairn.logs` section, which imports neither `log_on` nor `log_record`. Hello world is
  46,645 bytes again; a module that logs gets the whole loader. Every other caller (tests,
  the playground, `cairn mcp`'s `run`) keeps the whole loader. The next part of the loader
  that only some modules reach (`Http.Serve`'s, the exporters') goes in a region too:
  AGENTS.md says so.

## 2026-12-12: decision 0075, the verdicts on research K and L

- **Decided** by the maintainer, choosing the recommendation over adopting everything.
  Adopted: the host's crash trail (milestone 7), `agent.Steps` (Phase 6), error traces
  from the failing call (Phase 5), P-256 verification (milestone 6), rules for any proof
  verifier, pure WebAssembly modules bound with no capability (`extern`'s fourth cut or
  Phase 8), signed run receipts (Phases 5 and 7), a provider's evidence (fields now,
  checking after v0.1), and "not StarkWare's Cairo" in the README's FAQ. Deferred: keeping
  failed requests' recordings (Phase 5 must first choose between personal data kept
  encrypted and replay that stops at a masked value), navigation crumbs (the framework),
  credentials and zero-knowledge age proofs (after v0.1).
- **What happened.** The roadmap's Phase 4 card had listed HMAC and HKDF among
  `Std.Crypto`'s keyless parts, against decision 0036; it says hashing, comparing, random
  bytes and verifying a signature now, Ed25519 and P-256.
- **Lesson about reporting.** Both reports were saved, journaled and committed, but the
  maintainer heard almost nothing of them until asking; a report that comes back gets its
  summary to the maintainer when it lands, not at the end of the batch.

## 2026-12-12: decision 0076, names from stone

- **Asked.** What the framework of decision 0044 would be called, a synonym of stone or
  rock; and, the maintainer thinking out loud, that stones stack into a cairn as
  frameworks could stack on Cairn, which decision 0044 already expects.
- **What happened.** Bare names were looked up on npm and crates.io only: `dolmen` is a
  small npm package and free on crates.io, while `lintel`, `quarry` and `basalt` are
  taken by small packages on both. That matters little, since Cairn packages come from git
  and npm releases are scoped. Names big AI or developer tools own (Bedrock, Granite,
  Keystone) were set aside.
- **Decided** by the maintainer: Dolmen for the framework; Lintel, Quarry and Basalt kept,
  with suggested uses (a framework for interfaces, where packages come from, a host outside
  JavaScript) that the decision starting each piece of work settles. Calling packages
  "stones" is left to Phase 8.

## 2026-12-12: a quick check before pushing, and the fuzzer in CI

- **What happened.** The maintainer said the laptop ran "really hot". That day I had run
  two full `scripts/check.sh` runs at once (the main checkout and a worktree, each with its
  own build), after fuzzing; Spotlight then indexed the new build output, the load reached
  about 14, Emacs missed its five minutes in the editor tests twice, the Mac slept, and two
  pushes failed to reach GitHub. Run alone, the editor tests took 43 seconds.
- **Decided** by the maintainer, of two options ("quick local, full CI" or "full local,
  fewer cores"): the pre-push hook runs `scripts/check.sh --quick` (formatting, lints, the
  compiler's and the CLI's own tests, the corpus, the docs, journal and history checks),
  and CI, which already ran all of the full check and more on every push, also runs two
  fuzz seeds of 60,000 programs on every push or pull request that changes the compiler or
  a Cairn program. This replaces fuzzing on the laptop before each push (chosen on 8
  December): a break is found minutes after a push to a phase branch, and `main` still
  takes nothing that isn't green. On a laptop, `check.sh` holds cargo to four jobs, and
  heavy jobs run one at a time.

## 2026-12-12: three bugs research K and L found

- **A field named after its own type** (`record Line(Product Product, int Qty)`) hid that
  type's constructor inside the record's methods: `Product("copy", 1)` was C0207. C#
  allows both ("Color Color"); models trained on C# write it. A call by such a name now
  builds the type, in the checker (recorded as a use of the type, for rename) and in the
  code generator, which had found the field first too and called it "calling this".
- **`Some(Home())` where a `Place?` is wanted** checked but was C0301 when built: the
  checker typed it `Home?`, and the code generator can't turn an option of a record into
  an option of an interface after it is made. `Some`, `Ok` and `Err` now take the
  interface wanted as their contents' type when the value implements it, so the option is
  built as a `Place?` from the start.
- **`uses Nothing` on an `extern`** said C0262 twice: an `extern`'s clause was checked when
  declarations were collected, as every function's is, and again by the `extern` check.
  The second is gone; a project still reports it once.
- Each has a corpus program. Verified with the quick check; CI runs the rest and fuzzes.

## 2026-12-12: decision 0077, `Std.Time` and `Std.Random`

- **Decided** by the maintainer: the proposed names (Go's `Duration` printing, RFC 3339
  `Instant`s, a `Stopwatch` for the clock that never goes backwards, C#'s bounds for
  `Random.Int`, `Random.Bytes` and `Id` moved here from `Std.Crypto`).
- **What happened.** No machinery existed for standard-library code written in Cairn,
  which decision 0048 had asked for; the estimate of three to four hours didn't count it,
  and the maintainer was told so before it was built. A namespace is now a file of Cairn in
  the compiler (`src/std/`) with a file number past any project's (a project may have
  1,016 files), parsed once, collected with a program that opens it, its bodies' types
  taken from its own check, which the compiler's tests hold clean. A project joins the
  namespaces any file opens; each file sees those it opens (`Checker::def`).
- **`Host.X(...)`**: a handful of the loader's own functions (the two clocks, a sleep, a
  race of a task against a timer, the generator), callable only from a namespace's file,
  each checked as an ordinary signature so `await`, generics and `uses` need nothing new.
  **Dead end:** binding them as `extern`s would have brought the JavaScript-module rules
  (grants per module, value checks) for functions the loader owns.
- **What happened.** The sleep failed in `cairn test` at first: the loader only switches
  stacks when the module's `cairn.needs` section says so, and the new pause wasn't counted;
  it is now, as `HostFinishes` is. Hello world grew 1.1 KB with the new loader code, so it
  went into two regions left out of a module that imports none of it (46,824 bytes now);
  a region's marker is now matched exactly, since `host` is a prefix of `host-wait`.
- **Found.** In a static method, a sibling static method can't be called by its bare name
  (C# allows it): `Instant.Digits(...)` in the namespace's own code, until it is fixed.
  `Duration` had been the corpus's and the tests' example of a later phase's name; they use
  `Schema` now.
- **The virtual clock.** A sleep in a test is a timer the loader fires, earliest first,
  after every pending turn has run, so a 30-second timeout test takes about 4 ms and the
  clock then reads exactly 30 seconds later. The generator is sfc32 seeded by splitmix32.

## 2026-12-12: CI caught what the quick check didn't

- **What happened.** The first push of `Std.Time` passed the quick check and failed CI:
  `tests/stdlib.rs` holds every panic the loader can raise to decision 0041's list, and the
  loader had a new one, for `Time.Sleep` on a host that can't wait. That branch can't run:
  a module that sleeps says in `cairn.needs` that it waits, and such a host refuses it
  before it starts. It is a no-op now, as `host_finishes`'s is.
- **Decided.** The quick check now runs `tests/stdlib.rs` and `tests/examples.rs` too:
  each takes a few seconds, and this is what the quick check should catch. The split
  itself worked as meant: CI found it minutes after the push, on a phase branch.

## 2026-12-12: decision 0078, the design of `Std.Http`

- **Attempt.** A design round before building, on what decisions 0046, 0048, 0064 and
  0072 left open. Three probes of the compiler shaped it: a plain lambda is refused for
  `Func<Request, Task<Response>>`, so chapter 7's first example couldn't check; an
  `async extern` checks but is C0301 when built; functions and awaiting lambdas passed as
  handlers, with one task a request, already work.
- **Decided** by the maintainer, both as recommended: JSON written in camelCase, read
  exactly by a server and tolerantly by a client, with `[Name]` brought forward from Phase
  6; and a plain function accepted where a task-returning one is wanted, as a rule about
  function values. **Considered and not recommended:** names exactly as written (every
  field of a real API would need an attribute), one convention per type (more to
  remember), and tolerant reading on a server (it would read a request differently from
  the proxy in front of it, the fault decision 0072 took from GraphQL's history).
- **The order**, mine: `async extern` first, so `Std.Http` is Cairn over the loader's own
  functions, as decision 0048 said, and not a longer list of `Host.X` intrinsics; then the
  plain-function rule, JSON, the client, serving, the benchmark; streamed bodies second.

## 2026-12-12: `async extern`, the first step of decision 0078

- **Built.** An `async extern`'s import takes the task that waits before its arguments. The
  wrapper pauses as `await` does (`pause_call`), then asks whether the task was cancelled
  before it reads what came back. The loader wraps the JavaScript function so it may wait
  (`WebAssembly.Suspending`), makes whatever it returns a promise, checks what it settles
  to as a binding's result is checked, and races it against the task being cancelled.
- **Cancelling.** A cancelled task stops waiting at once (decision 0048: "the Cairn side
  has stopped"). With `signal: true` the function gets an `AbortSignal`. The import still
  has to give something back to a task that is unwinding, and `undefined` can't be an
  `i64`, so the loader gives `0n` for a `long` and `0` otherwise; nothing reads it.
- **A rejected promise with no `Result` to hold it is a panic.** `pause` never resumes a
  stack on a rejection, so the wait calls the loader's `end` with the panic, which rejects
  every call into the program, as a panic in any task does.
- **Worked first time**, but for the expected text of one message in the new test
  (`.Cents`, as the loader writes a path). A module with an `async extern` says it waits
  (`cairn.needs`), so a host that can't is refused at start, as for `await`.

## 2026-12-12: a hello world without the bindings' code

- **What happened.** `async extern` brought hello world to 48,518 bytes of its 51,200:
  every loader carried the code that binds `extern`s and checks what crosses, whether or
  not the module bound anything, and `Std.Http` is about to add more.
- **Decided.** That code (what a value must be to cross, the shapes each way, `bindExterns`)
  is a region of the loader now, kept for a module with an `extern` or a log, whose values
  go through the same checks, and left out otherwise. Hello world is 32,169 bytes, a third
  smaller than it has been since the bindings arrived. Only three captured built-ins of
  the region are named outside it, inside functions that never run without a binding.

## 2026-12-12: a plain function where a task is wanted, the second step of decision 0078

- **How a function value is held** decided the shape: one of type `Func<A, Task<T>>` is
  code that gives a task, so a function that gives a `T` can't simply be relabelled. A
  lambda's own code is made the way an awaiting lambda's is (its body a task's), told by
  a mark the checker leaves on its body. Any other function value passed as an argument
  is wrapped where it is passed (`expr_as`): a small value that holds it and starts a
  task that calls it.
- **The checker.** A lambda that waits for nothing, where a `Task<T>` is wanted, has its
  result worked out and then held to `T`; one that gives the task itself (`x => Load(x)`)
  is left alone. Where the task's kind isn't known yet (`Task.All`'s `Task<U>`, a generic
  `Func<T, Task<U>>`), the lambda says it.
- **Found: a statement that vanished.** `await Task.All([1, 2, 3], Double)` compiled to
  nothing: `Task.All`'s code gave up on a function that gives no task, said nothing, and
  the statement was left out; the program printed around the hole. `Task.All` wraps the
  function now, and a statement that can't be compiled and says nothing is reported as
  the compiler's own fault (C0399), never dropped.
- **Not done:** a named plain function given to a typed `let`, a field or a `return` of a
  task-returning type; only arguments and lambdas, which is what handlers are. The spec
  says so.

## 2026-12-12: `Std.Json` and `[Name]`, the third step of decision 0078

- **Decided while building:** JSON is its own namespace, `Std.Json` (`Json.Write`,
  `Json.Read<T>`, `JsonError`), brought forward from Phase 6 where the accepted list had
  it, since `Std.Http` needs all of it and a program can test it with no network. Read
  alone, it is exact unless `strict: false`: which way to lean can't come from who is
  calling, as it does in `Std.Http`, so it leans to the safe side.
- **How.** A value crosses to the loader in the plain form with the number of its type's
  descriptor (a new `cairn.json` section), the same descriptors bindings use; each field's
  entry gained its name in JSON, its `[Name]` or its own in camelCase, worked out by the
  compiler. The loader has its own reader and writer for the plain form. **Dead end:**
  reading with `JSON.parse` and the bindings' checks would have lost a key given twice, a
  `long` past 2^53 and any limit on depth, and its errors would have named Cairn's fields,
  not the JSON's.
- **The checker says what JSON can't carry at the call** (C0299), where the type is known:
  the namespace's own code is generic, and by the time it is compiled for a type the only
  place to point at would be inside the standard library. A type parameter there is
  refused too. **Found by the corpus program:** the check read a generic type's fields
  without its arguments, and refused every `Patch<string>` as "`T` stands for any type".
- **A slip in a name is said as the unknown property, not the missing field:** strict
  reading first settles which property is each field's, then reports one it doesn't have
  (with the nearest field when one is close by edit distance), then reads the values.
- **Not yet:** `Bytes` as JSON (base64 is the likely form), a type's own way of writing
  itself (an opaque `Duration` or `Instant` inside a record is refused today), and
  `Json.Read` into a class.

## 2026-12-12: an editor's view of a file ends at the file

- **What happened.** CI failed on `Std.Json`'s push in the editor tests, which ask every
  question at every place of every corpus program: `strict: false`, a label naming a
  parameter of `Json.Read`, has its declaration in the standard library's own source, and
  the list of a file's uses held that declaration, a place in no file an editor can open.
  "Go to definition" pointed outside the file, and a rename of any other name was refused,
  its check having moved that place with the edit. `Std.Time`'s corpus program had no
  named argument, so nothing had shown it.
- **Decided.** A file's uses are places in that file; a name of the standard library's own
  code has no definition to go to and can't be renamed from a program. The rename test
  now says which file and place it failed at.
- **Not in the quick check:** the editor tests take 76 seconds, more than the rest of it
  together. CI found this in minutes, on the phase branch, which is the split as chosen.

## 2026-12-12: `Std.Http`'s requests, the fourth step of decision 0078

- **Groundwork.** A standard namespace can now be built on others: `Std.Http` opens
  `Std.Json` and `Std.Time`, and a program that opens it has all three joined, though it
  may name only the types of those it opens itself. A program's own type with the name of
  one behind a namespace it opens (`Json`, under `Std.Http`) is refused, since the two
  would be one name in the program. Each namespace's check is made once and kept.
- **The loader's own `fetch`.** `Std.Http` is Cairn over one `async extern` of
  `cairn:http`, a module the loader supplies itself, to a program granted `Net` and no
  other; a program that names a `cairn:` module is refused (C0271), or it could reach the
  network under any capability it chose to write.
- **Decided while building:** a `Duration?` parameter made callers write
  `timeout: Some(Duration.Seconds(5))`, so the timeout and the body are plain parameters
  with defaults (`Duration.Seconds(30L)`, `Body.Empty()`, `[:]`). The compiler only wrote
  literal defaults at a call; the standard library's own parameters may now default to a
  value made of its types, worked out with none of the caller's names in sight. A
  program's own non-literal defaults are still to come.
- **Redirects** are followed by the loader hop by hop (`redirect: "manual"`), a `303` and
  a `POST`'s `301` or `302` going on as `GET`, as `fetch` has them, and `Authorization`,
  `Cookie` and `Proxy-Authorization` dropped once the origin changes. In a browser a
  script sees no redirect, so the browser follows them: the spec says so.
- **A body that isn't text** comes back one character a byte, so nothing has to be freed
  for a response nobody reads as bytes. **Not built in this step:** `response.Bytes()` and
  `Body.Bytes`, which come with streamed bodies; and an `async` function exported to the
  host, so the test's program gets its server's address from a binding.
- **Found:** `examples/07-async-fetch.crn` checks against the real namespace (its `Stars`
  field given its `[Name]`), but can't be built: a `?` that converts the error through
  `From` isn't compiled yet. That is its own piece of work.

## 2026-12-12: `?` that converts an error, which CI found missing

- **What happened.** The push of `Std.Http`'s requests went red on one step: the examples'
  test blocks. Examples 07 and 09 had been skipped for as long as `Http.Get` was a name for
  a later phase. With `Http` real, they reached their `?`, which turns an `HttpError` into
  the function's own error through `From`, and the code generator had never compiled that.
- **Found.** Chapter 2 has promised that `?` since Phase 2, and nothing held it: the
  checker let a `?` carry any error type out of a function that fails with any other, with
  or without a `From`, and the build then said no phase had it on its list.
- **Built.** The checker's rule (C0214, widened): the two error types are the same, or
  the function's has a `public static` `From` that takes exactly the other and gives
  itself, with a body, not `async`, not generic. The message says which to write: the
  `extend ... : From<...>` block, or `.MapErr(e => ...)?` where the type can't have one.
  The `?` is a call, so what `From` uses is asked of the function the `?` is in. The code
  generator asks the same question and calls it on the way out.
- **Not built.** A type has one `From`, since a type has one method of a name: a second
  `extend AppError : From<IoError>` is still C0211. Telling several apart by what they
  take is a design question of its own, and the spec now says so.
- **Found on the way.** Example 07 built for the first time, so its test ran, and failed:
  a test's setup runs the file's top-level `let`s, and the example's was its two requests.
  The loader had refused to start any module joined to `Std.Http` without `Net`; now it
  starts, and the request function stops whatever calls it ungranted, since code that
  reaches it has to declare `Net` and a program that declares it ungranted never starts.
  The example keeps its tuple `await` in a function, so its pure test stays pure. Run with
  a stand-in for `fetch`, it prints one repository and one that doesn't exist.
- **Left.** A program that forgets `using Std.Http;` still checks, because `Http`,
  `HttpError` and `HttpResponse` are also in the checker's table of names for later
  phases, and is then told a later phase compiles it. They leave the table when
  `Http.Serve` lands and the name is whole; six corpus programs gain their `using` then.

## 2026-12-12: a handler's `Request` and `Response`, and a wall the standard library lacked

- **Built.** The handler's side of `Std.Http`, in Cairn with no host behind it: a request's
  `Method`, `Path`, `Query(name)`, `Header(name)`, `Text()` and a strict `Json<T>()`;
  `Response.Text`, `Json`, `Status` and `Invalid`, then `WithStatus`, `WithHeader` and
  `Public(maxAge)`. One `Request` type is the one `Http.Send` sends and the one a handler
  is given, so `Request.Post("/orders", Body.Json(order))` calls a handler in a test.
- **Decided while building.** `Path` is the path as it was sent, nothing decoded, so the
  program sees what every proxy in front of it saw; `Query` decodes (`+`, `%C3%A9`) and
  leaves what isn't an escape as written. A request remembers which headers were asked
  for, which is what the host will write `Vary` from. `Response.Invalid` leaves the name
  of the program's type out of what it says. A response is read back in a test through
  `StatusCode`, `Header` and `Content`, since `Response.Status`, `Text` and `Json` are
  already the ways of making one and a type has one member of a name.
- **Found.** `opaque` held only between the files of a project, so a program of one file
  could write `Body("x", "y")`, read `Duration`'s nanoseconds, or call a helper the
  standard library never meant to offer. Nothing dangerous is opaque yet, but the keys of
  `Std.Crypto` will be, and "it has no bytes to read" has to be true of them. The wall
  (C0252) and `private` (C0246) now treat the standard library's files as files like any
  other. What a program reads of a response or a request is a public property; the
  fields behind them have other names.
- **Not built.** `request.Bytes()` and `Response.Bytes`, with streamed bodies.

## 2026-12-12: `Http.Serve`, and what four hosts said about it

- **Built.** Step 5 of decision 0078. `Http.Serve(handler)` is a loop in Cairn over two
  functions of the loader's own module `cairn:serve`: wait for the next request, answer
  it. The loader's `serve` region is the server. Each instance of the program runs the
  entry file up to `Http.Serve` and holds a seat; the server keeps a pool of them (16),
  a queue behind it (256), and makes a new instance when a request finds none free. A
  panic ends its request with a `500` that carries a request id and nothing else, and its
  instance, which is replaced when one is next needed. A program that never reaches
  `Http.Serve` three times running stops being restarted for every request.
- **Before the handler.** More than 100 headers is a `431`; a `POST` with no header of
  the sender's own and no `Content-Type` or a form's is a `403`; a body over 1 MiB a
  `413`; a body that isn't UTF-8 a `400`. Only `POST` is checked: a browser asks first
  about a `PUT`, a `PATCH` or a `DELETE` from another site, and a program that doesn't
  answer a preflight has refused it. `Basic` credentials don't count as written on
  purpose, since a browser sends the ones it remembers as it sends cookies.
- **Going out.** `no-store` unless `Public` and the handler read neither `Authorization`
  nor `Cookie`; when it did, the response goes out `no-store` and the log says so,
  where the spec had said "refused". Refusing would turn a caching mistake into an
  outage, and the safe answer was already to hand. `Vary` is written from the headers
  the handler asked for. A header whose value would start another header is dropped.
- **Stopping.** An interrupt stops the listening; a request in flight gets a `503`;
  idle instances are told serving is over, `Http.Serve` returns in each and what follows
  it runs. The first try cancelled every instance, idle ones too, so nothing after
  `Http.Serve` ever ran: only an instance with a request in flight is cancelled now.
- **The pool miscounted.** Under seven requests at once the count of instances being
  started drifted with timing, and a request could wait for an instance nobody was
  making. Instances not made yet and instances made but not yet asking are counted
  apart now, and an instance the server asked for says so with what it was asked with,
  in place of a guess from the order they arrive in. An instance that can't be made at
  all (the host out of memory) is counted too, so its requests don't wait for good.
- **Found on `workerd`.** Every second request failed. A worker's host ends what one
  request started when that request is over, and cancels it if another request wakes
  it: an instance waiting for its next request is exactly that. First fix tried: let
  the instance go after its one request and leave it paused. Measured under Node over
  30,000 requests: about 45 KB lost a request, and a hang at request 16,375. A paused
  instance is never freed. **Decided:** in a worker each request has an instance made
  for it; after its one request `Http.Serve` returns, the rest of the program runs, and
  the answer goes out when the instance has finished, so nothing outlives the request.
  The same 30,000 requests then hold steady, at about half a millisecond each on a debug
  build against 83 microseconds for an instance that stays. `workerd` says it is Node
  under a recent compatibility date, so it is known by what it calls itself.
- **Also from the hosts.** An oversized body answered before it was read reset the
  connection, so the client never saw the `413`: the rest is read and dropped, up to
  eight times the limit. An empty answer got a content type from the host; it has no
  body now. With those, Node, Deno, Bun and `workerd` print the same 17 lines, and
  `scripts/test-hosts.mjs` holds each to them on every push.
- **A handler keeps no state.** C0295 covers a handler given to `Http.Serve`: what it
  touches and calls is kept under a key of the call's own, so the chain is found as a
  `[Tool]`'s is. A lambda written in the entry file's own statements slipped through,
  the file's top-level values being its locals; so inside a handler anything from
  outside the handler that can change counts, a function's local included.
- **`cairn run`.** `--listen 127.0.0.1:3000` says where; otherwise `CAIRN_LISTEN`, `PORT`,
  or `127.0.0.1:8080`. An address off this machine is refused. The command can't catch a
  signal (no `unsafe`, no dependency), so a `kill` aimed at it alone would have left the
  program serving: the program is told who started it and stops within half a second of
  that command going. A terminal's Ctrl-C reaches both anyway.
- **Out of the table.** `Http`, `HttpError` and `HttpResponse` left the checker's list of
  names for later phases, so a program that forgets `using Std.Http;` is told so, with
  the fix. Three corpus programs gained the line and two took another later-phase name.
- **Left.** A namespace written in full (`Std.Http.Http.Get`) still checks and then isn't
  compiled, `Std` being in that table. The command's exit code after a signal is the
  signal's. The pool's and the queue's sizes wait for the benchmark against Rust.
  Hello world's loader grew by 2,016 bytes, to 34,397 with its module against a budget of
  51,200: the parts of serving inside `instantiate` and `run` aren't in a region yet.

## 2026-12-12: CI's two objections to the server

- **What happened.** CI went red on the `Http.Serve` commit in two jobs; the fuzzer passed.
- **Tests that leaned on the placeholder.** Five tests of the checker and the code
  generator wrote `Http.Get` or `HttpError` as a name from a later phase. They use `Llm`
  and `ModelError` now. The pre-push check runs neither file, which is how they got
  through: after a change to what the checker knows, the whole of `cargo test` is run
  once before the push.
- **Deno, stopped by the wrong process.** CI installs the hosts with scripts off, which
  leaves `deno` as a script that starts the real binary and waits. The interrupt that
  stops a serving program ended the script, so the test saw `SIGINT` where it wanted a
  clean exit; here the command is the binary itself, so it passed. The hosts script
  runs the binary from Deno's platform package, as it already did for Bun.
- **While waiting.** The command-line side of serving (signals, and the watch on
  `cairn run`) moved into the loader's `serve` region: hello world is 33,739 bytes, 658
  fewer.

## 2026-12-12: the server benchmark against Rust

- **Attempt.** Step 6 of decision 0078, the measurement decision 0064 asked for: one small
  service in Cairn (`Http.Serve` on Node), in TypeScript (`node:http`) and in Rust (axum
  on tokio, native; the maintainer allowed cargo to download them), the same requests at
  the same rate, the slowest 1% and peak memory held to twice Rust's. It is in
  `bench/serve/`, run by `scripts/bench-serve.mjs`.
- **The load's shape, settled here** as decision 0064 left it to be: 500 requests a second
  on a timetable over 32 connections, 20 seconds after 5 of warm-up, five rounds taking
  turns with a fresh process each, the middle round's times and the most memory of any.
  A request's time counts from when it was due, so a stall is charged for all it delayed.
- **Dead end: a load that sleeps.** The first generator gave each connection a thread
  that slept until its next request was due. On macOS it woke about 2 ms late, and Rust
  "took" 1.8 ms at the middle. One thread that never sleeps and waits on no socket took
  its place: Rust's middle became 0.23 ms. It costs a core while it runs.
- **Dead end: lost requests.** Two of ten thousand got no answer from Cairn. The
  generator took the connection last freed, so the others sat idle until Node closed them
  after five seconds, and a request sent as one closed was lost. It uses the one longest
  unused now. An earlier 14 lost with a pool of one were most likely the same thing: seven
  more runs with that pool lost none.
- **Dead end: the collector.** Cairn's 99% mark was 25 to 54 ms with stalls of 60 to 80.
  `--trace-gc` showed no pause over 2.3 ms. A profile showed single log writes taking
  18 ms: Node writes to a file on `stderr` and waits, and Spotlight had a core and the
  disk to itself at the time.
  With the log going nowhere the mark was 0.8 ms. Logs go to `/dev/null` for all three,
  and `--diagnose` measures the log to a file (the mark holds on a quiet disk; the
  slowest request was 20 to 62 ms in three rounds of five).
- **Dead end: the machine.** Some rounds still showed 30 to 130 ms, Rust's too. The
  generator now reports the longest its own thread went without a turn; a round where
  that is over 5 ms is run again. After that the five rounds agreed to 0.03 ms.
- **What happened.** The slowest 1%: Cairn 0.81 ms, TypeScript 0.48, Rust 0.34. Peak
  memory: 204 MB, 93 MB, 3.9 MB. The middle: 0.57, 0.40, 0.29 ms. Sent as fast as each
  answers: 3,120, 6,716 and 19,109 a second. Processor at the fixed rate: 27%, 15% and 8%
  of a core. Built from nothing: 35 ms against 45 seconds. Both halves of the bar miss:
  2.3× and 53×.
- **Where the time goes.** I guessed the stack a handler runs on under `await`, since
  the profiler called a quarter of the time "(program)". Wrong: a host call there is
  45 ns against 24, and the same work 241 µs against 229. Timing the handler's work on
  the largest request (256 µs) on the main stack named it: the loader's own JSON reader
  about 30%, each record and list read made as a fresh array with every item defined
  about 23%, text encoded to UTF-8 twice about 12%, and 829 host calls, 680 of them
  `Split` making one word each. The request log is another 0.04 ms a request.
- **Where the memory goes.** Node holds 53 MB before a request. Cairn allocates 73 KB a
  request against TypeScript's 18; 8 MB is live after a full collection, but the engine
  keeps a heap of 148 MB against TypeScript's 21. The collector paused 77 ms in 25
  seconds, 4.3 ms at most. So neither miss is its pauses, and the garbage is the
  loader's JavaScript, which memory freed per request and value records wouldn't touch.
- **Decided.** Nothing is built on the misses: decision 0064 says a miss names its cause
  first, and what these open is the maintainer's to say. The causes are in
  `bench/serve/README.md`.
- **The pool and the queue.** An instance costs about 110 KB at rest and 0.6 ms to make.
  With a model that takes a second, 256 in flight held 162 MB and 1,024 held 347 MB.
  Behind a pool of 16, a queue of 256 refused nothing and had half its requests wait
  4.4 seconds; a queue of 16 kept every answer within 2.0 seconds. The defaults are now
  256 instances and a queue as long, from 16 and 256.
- **Left.** Not measured with `wasm-opt` (not installed here), on a host other than
  Node, or with a handler that waits against Rust. CI runs the benchmark's quick form
  and judges no time. Dependabot doesn't watch `bench/serve/rust` yet.

## 2026-12-12: the fuzzer's seed 220, a `ToString` given arguments

- **What happened.** The push of the server benchmark started the fuzzer, and one of its
  two seeds broke the first promise: `words.ToString(w => w.Length >= minLength)` on a
  `List<string>` had no errors and didn't build. The benchmark only set it off (the
  workflow runs when a `.crn` file changes); the gap is older.
- **The cause.** `ToString`, `Equals` and `GetHashCode` are members every value has. For a
  type the program declares, the checker reads the call against the member's signature.
  For a type the language has (a number, a string, a list, a map, an option, a tuple) the
  member has no type of its own, since calling one "goes another way", and that way only
  handled `ToString()` with nothing in the brackets. Anything else fell through as a call
  of something unknown: any arguments, any result.
- **Decided.** A call of one of the three on such a type is held to its signature: C0205
  for the count, C0204 for what `Equals` is given, and the result is a `string`, a `bool`
  or an `int`, not unknown. `tests/corpus/errors/C0205-universal-member-arguments.crn`.
- **Left.** `xs.Equals(ys)`, `n.GetHashCode()` and `map.ToString()` check and are refused
  by `cairn build` (C0301), and none is on the fuzzer's list of what a later phase
  compiles. The fuzzer hasn't met them because it only swaps in names a program already
  has. Seen while fixing this; not changed here.

## 2026-12-12: the server's time and memory, after the miss

- **Asked.** The maintainer, of the benchmark's miss: speed up the three costs it named,
  and 204 MB against Rust's 3.9 MB is unacceptable, so have an independent agent research
  how to bring it down. Then, on hearing what `ToBytes().Count` cost: find more like it.
- **The loader, three changes.**
  - *Arrays.* A list or record read from outside was built item by item with
    `defineProperty`, so a setter put on `Array.prototype` couldn't see the items. An array
    made with its items already there (a literal, or `Array.from` of a length) is as safe,
    since writing an index the array owns never looks at the prototype, and costs a
    fraction: `blank(n)`, then plain assignment.
  - *The JSON reader.* Strings are cut whole from the text where they have no escapes,
    numbers are matched by one pattern, and the path to each value (`$.turns[3].text`) is
    no longer built as the reader goes: a document of the wrong shape is read a second
    time, keeping paths, to say where. Fields that arrive in the order the record declares
    them, which is how every serializer writes them, are matched without a lookup.
  - *UTF-8.* `ToBytes` asked the length and then wrote, encoding twice. The bytes made to
    count are kept for the write.
  - Timed in the handler alone: the largest request from 338 µs to 246, the mix from 183
    to 150, with the same answers.
- **Dead end.** The profiler, on the real server. It showed Node's own HTTP code, the
  loader and "(program)", and almost nothing of the handler, because code running on a
  suspended stack isn't sampled where it runs. Timing copies of the service with one piece
  of work taken out each found what it couldn't.
- **What that found.** `prompt.ToBytes().Count`, the benchmark's count of a prompt's
  bytes, cost 65 µs where `let raw = prompt.ToBytes()` cost 10. The `let`'s buffer is freed
  when its block ends. The other is a buffer nothing can reach and no block owns, so it
  waited for the collector, and the collector doesn't run in the middle of a loop or a
  request: the module's memory grew to hold every one of them, and memory that has grown
  never shrinks. A loop of ten such expressions took the memory from 64 KB to 4.8 MB in
  5,000 turns and hadn't finished 200,000 turns after five minutes.
- **Decided.** A buffer made in the middle of an expression and only read there is freed
  as soon as it has been read: a property, an index, `Get`, `ToList`, `ToText`, the buffer
  a slice is cut from (a slice is a copy), what `CopyFrom` is given, and what a `foreach`
  loops over (freed after the loop, and by a `return` or an outer `break` on the way
  past). `text.ToBytes().Count` makes no buffer: the host says how long the text is in
  UTF-8. The same loop now holds 64 KB and runs 200,000 turns in 2.4 seconds. A user's own
  `ToBytes` or `Slice` is not touched, since it may hand back a buffer it keeps.
  `tests/corpus/run/buffers-temporary.crn`, and `tests/host/shared-bytes` holds the memory
  to no growth. The first version missed the buffer a slice is cut from; that test caught
  it.
- **Measured and left.** A buffer freed at its block's end costs 430 ns, nearly all of it
  registering with the collector and taking that back (550 ns for the pair in JavaScript
  alone). Not registering a buffer whose block will free it would make it ten times
  cheaper and would leak the block when a panic passes it. Not changed.
- **What a request allocates now.** 42 KB, from 73 KB, sampled on the real server with
  every allocation counted, collected or not. No one source is over 12%: what a suspended
  call costs the engine (5 KB), the JSON reader's tree and the arrays handed to the module
  (9 KB between them), `Split` making a string a word (2.4 KB), promises and their
  callbacks (4 KB), the request's log record (2.4 KB), Node's own HTTP code. The next
  large cut is reading JSON straight into records, with no tree between.
- **The research** (`docs/research/2026-12-12-server-memory.md`, report M) ran nothing and
  said so. Its main claim was an inference from V8's source: that most of the 150 MB of
  growth is the young generation, which V8 lets reach 128 MB on a machine with this much
  memory, and not anything the program needs. Measured the same day, it holds:

  | Under the benchmark's load | Whole process | Young generation | Old generation | Outside the heap |
  |---|---|---|---|---|
  | 500 a second, as sent | 169 MB | 78 MB of 128 | 12 MB | 5 MB |
  | as fast as it can go | 221 MB | 107 MB of 128 | 22 MB | 6 MB |
  | 500 a second, young generation capped at 8 MB | 104 MB | 13 MB of 16 | 14 MB | 4 MB |
  | as fast as it can go, capped at 8 MB | 133 MB | 16 MB of 16 | 31 MB | 5 MB |

- **The cap costs no time.** Without the probe: 141 MB and a 99% mark of 1.07 and 1.11 ms
  uncapped (with one request of 78 and 95 ms in each run, when the young generation is
  first collected at full size); 113 MB and 0.71 ms at 16 MB; 101 MB and 0.74 and 0.77 ms
  at 8 MB; 94 MB and 0.69 ms at 4 MB, and no request over 2.3 ms in any capped run. The
  TypeScript service under the same cap holds 88 MB.
- **Dead end.** Setting the cap from inside the program (`v8.setFlagsFromString` before
  the server starts) changed nothing: 143 MB. Node says as much. It has to be on the
  command line or in `NODE_OPTIONS`, so it is the launcher's to pass (`cairn run`, a
  container's command), or a worker's `resourceLimits`.
- **Not decided.** Whether Cairn's launcher passes a cap, and what the memory bar is: no
  program on Node comes within twice a native one's 3.9 MB when Node holds 53 MB before
  the first request. The report's question for the maintainer is whether the promise is
  twice Rust (a second, native host on Wasmtime, 10 to 20 MB estimated and unproven) or no
  heavier than TypeScript on the same host.
- **The benchmark again**, on the same machine with nothing else running
  (`bench/serve/results/2026-12-12b.json`): Cairn's slowest 1% 0.70 ms in every one of
  five rounds, against Rust's 0.36 and TypeScript's 0.49. That is 1.96× Rust's, inside
  the bar of 2×, where the first measurement was 2.3×. It is inside by a little: against
  the 0.34 ms Rust did in the first measurement it would be 2.06×. Capacity 3,562 a
  second, from 3,120. Peak memory 197 MB, from 204: unchanged, as the measurements above
  say it would be without a cap.
- **A test that objected.** `the_loader_has_no_string_that_spans_lines` counts backticks
  on each line of the loader, and a new comment had one inside a pair. Reworded.

## 2026-12-12: the site's secrets, after a video about Terraform

- **Asked.** The maintainer shared an account of the attack on HashiCorp's repositories
  and asked what Cairn can take from it. One account, a video's, not checked against
  another: a bot's stolen token pushed a branch carrying a new workflow file, and GitHub
  hands a repository's own secrets to any workflow on any pushed branch.
- **What happened.** Cairn's repository had the same hole. The two secrets that publish
  the site were repository secrets, so a branch with a new workflow could have read them,
  and the rule that protects `main` doesn't cover branches. Every workflow GitHub had run
  in the repository was read: all ours, and nothing that named a secret from a branch.
- **Decided.** The secrets belong to an environment, `site`, that only `main` may deploy
  to and no administrator can bypass; `site.yml`'s deploy job names it. The maintainer
  made the environment, rolled the token (the old one is dead) and deleted the
  repository's copies. `SECURITY.md`'s command to verify a release now names the workflow
  and the branch that must have signed it: `--repo` alone accepts any workflow on any
  branch. Sent as its own pull request, 58, from `main`, so it deploys by itself.
- **Left.** Until that pull request merges, `main` can't publish the site: the job still
  asks the repository for secrets it no longer has. Ideas for the language from the same
  conversation (a `Secret<T>` whose characters can't be reached, a secret granted with
  where it may go, a lock file that records what each package may reach) are not written
  up or decided.

## 2026-12-12: the bar, split by where a program runs (decision 0079)

- **Asked.** With the research's question in front of them (twice Rust by way of a native
  host, or no heavier than TypeScript on the same host), the maintainer asked first:
  is a bar of 1.5× Rust on speed and twice on memory unreasonable, or not possible?
- **Answered, from the measurements.** Neither is unreasonable. On Node the memory one is
  not possible: the engine holds 53 MB before the first request and the Rust service
  peaks at 3.9. The speed one is at the edge there: TypeScript itself is 1.4× Rust, so
  1.5× means Cairn within a tenth of hand-written TypeScript while doing more than it
  does; a guess of 0.60 to 0.65 ms from the cuts that are known, which is about 1.7×,
  and it was said to be a guess. On a native host both are plausible and neither is
  measured: the research's estimate for memory there, 10 to 20 MB, is already over twice.
  Also said: the ratio is harsh partly because the baseline is tiny, and what Cairn
  controls is the growth under load (144 MB uncapped, 48 capped, against TypeScript's 18
  and Rust's 2.3).
- **Decided**, by the maintainer: "TypeScript bar now, Rust bar for native." On a
  JavaScript engine, the slowest 1% within 1.25× the TypeScript version's and no more
  memory, with `cairn run` capping the young generation; 1.5× and twice Rust's as the
  target of a native host, measured by a spike before it is promised. Decision 0079
  replaces 0064's bar and nothing else in it.
- **Both halves of the new bar miss the day it is set**: 1.43× and 2.1× (1.1× capped).
  The record says so, and so do the results file and the site's card, which now judge
  against TypeScript and give the ratios to Rust beside.
- **Mine, and flagged.** 1.25× and "no more than" were my example when I proposed the
  option; they were accepted with it and are listed as open in the record. So is the
  spike's "few days".
- **Not built here.** The cap in `cairn run`, the spike, JSON straight into records, the
  benchmark on other hosts. The benchmark's committed measurement ran uncapped.

## 2026-12-13: `cairn run` caps the young generation

- **Asked.** "Yes, build the cap", the first piece of decision 0079.
- **Checked first: does it cost a program that isn't a server?** The two computation
  benchmarks that allocate most, `bench/prompts` and `bench/json`, took the same time
  with and without it in four runs each (144 to 147 ms, 12 to 13 ms). So every
  `cairn run` gets it, not only one that serves.
- **Built.** `cairn run` puts `--max-semi-space-size=8` before the program, unless
  `NODE_OPTIONS` already names a size, in either spelling V8 reads; then it passes
  nothing, because a flag on the command line would win over the owner's. That settles
  one of the record's open points: `NODE_OPTIONS` is how an owner says otherwise, and
  there is no flag of Cairn's own. `cairn test` and the snippet runner are unchanged.
- **Tested** by a program that asks its host what Node was started with and how far a
  half of the young generation grew after 64 MB of short-lived objects: 8 MB under
  `cairn run`, 2 MB with the owner's own 2, where plain `node` let it reach 16
  (`crates/cairn/tests/run_memory.rs`).
- **The benchmark starts Cairn the same way**, reading the size from the launcher's
  source so the two can't drift, and `--diagnose` adds the uncapped program.
- **Measured, and half of it thrown away.** A full run, five rounds, six servers: 100.7 MB
  capped, 199.3 MB uncapped, TypeScript 92.6. That is 1.09× TypeScript's, still over a bar
  of no more. The times are not kept. Every server took about three times as long as the
  day before, Rust included (1.01 ms at the 99% mark against 0.36): a browser tab had a
  core to itself for the whole run. The ratios in it (1.31× TypeScript's on the slowest
  1%) are not evidence of anything either. The results file of 12 December stays the
  newest, with its findings saying what was measured since; a timed run with the cap is
  owed, on a quiet machine.
- **Left.** Whether the loader says a word when it serves on Node with no cap (a program
  started by `node` directly gets none): not built, still open in the record.

## 2026-12-13: the timed measurement with the cap, and what spoiled the first one

- **Asked.** To run the timed measurement the morning's run owed, and, when Low Power Mode
  turned out to be on, to compare the benchmark with it on and off.
- **Looked before running.** Fifteen seconds of load on the Cairn server alone: half the
  requests under 0.91 ms where 12 December had 0.55. So the machine was still not right,
  and eight minutes would have been thrown away again. Not run.
- **Suspects.** Spotlight indexing (three cores; gone after nine minutes, and the probe
  was no better). Low Power Mode, on for mains and battery: the maintainer says it always
  has been, so the earlier measurements had it too. A browser's graphics process holding a
  whole core, with the window server at half of one beside it. Single-thread speed was
  untouched (`bench/prompts` in 145 ms, as that morning), and a 1 ms timer fired 0.36 ms
  late at the middle: the machine was slow to wake, not slow to compute.
- **What it was.** The browser. Its graphics process went quiet, and the full run that
  started then gave 12 December's times again with Low Power Mode still on: Rust 0.29 and
  0.35 ms where the morning had 0.43 and 1.01.
- **Measured** (`bench/serve/results/2026-12-13.json`, five rounds that agree): Cairn
  0.54 ms at the middle, 0.67 at the 99% mark, 1.62 slowest, 101.0 MB; TypeScript 0.40,
  0.49, 1.61, 92.5 MB; Rust 0.29, 0.35, 0.51, 3.8 MB. Against the bar: 1.38× TypeScript's
  slowest 1% (1.25× allowed) and 1.09× its memory (no more allowed). Both still miss.
- **What the cap did to time.** Nothing bad: 0.67 ms for 0.70 at the 99% mark, and the
  slowest request 1.6 ms for 4.4, the long pause of an uncapped run being the first
  collection of a full-sized young generation.
- **Kept as practice.** Probe for fifteen seconds before a measurement; the README says so.
- **Left.** The same run with Low Power Mode off, which needs the maintainer to switch it.

## 2026-12-13: the server benchmark with Low Power Mode on and off

- **Asked.** "We can compare with both on and off fresh", after I had said to leave the
  mode alone because the earlier measurements had it on.
- **Measured**, the full benchmark twice, an hour apart, a quiet machine both times. On is
  the record of the entry above. Off: Cairn 0.33 ms at the middle and 0.64 at the 99%
  mark, TypeScript 0.25 and 0.51, Rust 0.18 and 0.41; 6,014, 10,763 and 28,641 requests a
  second where on gave 3,582, 6,757 and 19,047.
- **What it shows.** The mode costs every server about 38% at the middle and a third to 40% of
  what it can do, evenly, so no ratio of middles moves (Cairn 1.35× TypeScript's on, 1.33×
  off). The 99% mark is another matter: off, it is no better for anyone and less steady.
  Cairn's went 0.63, 0.63, 0.64, 0.74, 0.75 over the five rounds; on, it was 0.67 or 0.68
  every time.
- **What that does to the bar.** 1.26× TypeScript's slowest 1% off, 1.38× on, against
  1.25×. A miss either way, and the size of it is the power setting's more than Cairn's.
  A bar on one machine's 99% mark is soft by that much.
- **Decided.** The record stays the run with the mode on: its rounds agree, the earlier
  measurements were taken that way, and it is how the machine is kept. The comparison is
  in the benchmark's README, not in `results/`, so the site draws the record.
- **Wrong earlier.** I told the maintainer the mode couldn't be why the morning's run was
  slow, which was right, and implied it made no difference worth measuring, which was not.

## 2026-12-13: reading JSON in one pass, and what measuring first showed

- **Asked.** "Yes, start it", of JSON read straight into records, which I had called the
  largest cut left.
- **Measured first, and it wasn't.** Reading a request's body took 7.5 µs over the
  benchmark's mix (28 for the largest; `JSON.parse` 5.5). On the real server, by what each
  variant can do with 32 connections kept busy, Low Power Mode off: Node's HTTP server
  alone 60 µs a request, TypeScript's service 90, Cairn answering `ok` without looking
  108, the whole Cairn service 168. Built up a step at a time: route 1, body read as JSON
  13, prompt 10, stand-in model 14, reply read 9, answer written 12.
- **So the miss is spread.** Of 78 µs over TypeScript: about 35 before the handler runs,
  13 to 21 the request's log record, 30 the handler's work over TypeScript's. What I said
  of JSON came from the first measurement's shares, before the reader was rewritten.
- **A mistake in the measuring.** My script sent the server's log to a file for a while,
  to see why a variant would not start. Every figure from those runs carried about 8 µs
  of writing to disk. Run again to `/dev/null`, as the benchmark does.
- **Built anyway, smaller.** The record's list still has it and it allocates a fifth of a
  request. Not in the module: the profile put 3% of the reading there. In the loader,
  `jsonQuick`: one pass led by the type, for a text whose properties come in the fields'
  order; anything else throws to the reader there was. A `None` left out is read on the
  quick way when the reading is strict, and not otherwise, since a forgiving reader looks
  for a field left out under other spellings.
- **What the profile said next.** A third of the time was a string read a character at a
  time: one sticky pattern finds the plain stretch instead. Then `blank`: 12% of reading
  a list of 24. `Array.from` over a length takes 0.8 µs for twelve items and 1.5 for
  thirty-two; a literal takes 0.02. Literals to sixteen now, and past that
  `Array(...kept)` from one kept array a length, 0.16 µs, to 256.
- **Dead ends.** Comparing a property's name a character at a time instead of with
  `startsWith` changed nothing. Kept, since it asks nothing of `String.prototype`.
  A record whose two fields a forgiving reader could fill from one property, to test that
  case: the checker refuses the type (C0299), so the case can't arise.
- **Tested.** `tests/host/json-quick`: each text read alone (quick if it can be) and as
  the second property of a record whose first comes after it (always the long way); 24
  good texts, 54,069 with one small change of which 7,865 are still the value, 18
  careless ones; every answer the same. That the quick way is the way taken is checked by
  counting calls only the long way makes. Breaking the list's comma check in a copy made
  the test fail. The whole suite passes.
- **Measured after** (Low Power Mode off, so not the record): reading 4.3 µs for 7.5, the
  largest 15 for 28; the service 158 µs for 168, 6,290 a second for 6,014; peak 95.7 MB
  for 101.3, 1.04× TypeScript's. The 99% mark at 500 a second: 0.78 ms against
  TypeScript's 0.60, where the run before the change had 0.64 against 0.51. Nothing to
  read into either: the rounds range over 0.70 to 0.82. One run between was thrown away,
  started as a build finished.
- **Left.** The record's run, with Low Power Mode back on. The 35 µs before a handler
  runs, which nothing on decision 0079's list names. The loader for a module that reads
  JSON is 7 KB larger.

## 2026-12-13: the time a request costs before its handler runs

- **Asked.** "Yes, that next", of the time a request costs before its handler does
  anything, the largest piece the measuring had found.
- **Timed piece by piece.** Timers along the path in a copy of the built server that
  answers `ok`, one connection: 94 µs from headers to the answer handed to the socket.
  Node's own: 13 waiting for the body, 32 in `writeHead` and `end`. The log record 17.
  `fromShape` over the request's list 8. The body decoded and awaited 7, the program
  woken 6, its request built and its answer made 4, the answer taken 4.
- **The log record after the answer.** It was written before the answer went out, so
  every caller waited for it. Where the loader listens itself it is queued and written by
  `setImmediate`, in the same turn of the loop; `stop` writes what is owed. A host that
  calls `serve.handle` gets it as before, since nothing says the instance lives on after
  the answer. The spec says so now.
- **The list.** `fromShape` defined each item of a list with `defineProperty` and built
  each item's path as text, for an error almost no value has. Now `blank(n)`, plain
  writes, and the path worked out in a `catch` for the one item that doesn't fit: 7.6 µs
  to 1.3 for a request's dozen strings.
- **Found by the test for it.** I wrote a test with setters on `Array.prototype`'s first
  items, to show the list still wrote past them. It failed on records: `fieldsIn` wrote
  each field to an empty array, the setter took it, and `fresh`, which was there to
  protect it, copied what the getter gave. The program printed `Row(Name: "stolen", Tags:
  ["s", "t", "o", "l", "e", "n"])`: a string read as a list. On the committed loader
  the same test ends the program with a `TypeError` from the host. Older than today, and
  in decision 0071's ground. Fixed for records, and for a map's and a set's keys and
  values, which had it too; the two copies `fresh` made are gone with it.
- **Not looked for.** The same pattern elsewhere in the loader (JSON's long way, the
  serving code's own arrays). For the independent review.
- **A wrong reading on the way.** The test said 100 setter calls after the fix. Node
  loading its crypto code for the map's first hash seed, inside the window; the older
  test beside it already says to make a map first.
- **The body.** `isUtf8` and `toString` where there was a fatal `TextDecoder` over a
  joined copy: two thirds of the time, a microsecond or two.
- **Tried and left.** Young-generation caps of 1, 2, 4 and 16 MB against 8: within 3% of
  each other, 8 no worse than any. Running the handler from the body's `end` event
  without a promise between: it reorders Node's work and saves none.
- **Measured** (Low Power Mode off, so not the record). Capacity: the `ok` server 108 µs
  a request to 86, the service 158 to 130, TypeScript's 88. Benchmark, five rounds:
  Cairn 0.31 ms and 0.60 (rounds 0.60 to 0.62), 97.6 MB, 7,501 a second; TypeScript 0.26
  and 0.50, 91.9 MB, 11,011; Rust 0.18 and 0.39, 3.7 MB. 1.20× on the slowest 1%, inside
  the bar; 1.06× on memory, over. A profile under load has no function of the loader's
  over 2%.
- **Left.** The record's run with Low Power Mode on. Memory. The log record itself still
  takes 17 µs of the thread where it takes 5 alone.
- **CI went red on the push, for the heading.** This entry was headed with a `µ`. A
  heading's letters go into its address as they are, the search page refuses an address
  with a letter outside ASCII, and `test-history.mjs`, which only CI runs, fails for an
  entry with no address. Reworded. `history_site.py --check`, which the pre-push hook
  does run, now names such an entry, so the next one stops before it is pushed.

## 2026-12-13: the fuzzer's seed 290, a member of a task

- **What happened.** The fuzzer's run on the push before went red on one of its two
  seeds: an internal compiler error, "a statement couldn't be compiled, and nothing said
  why", for `await foreach (x in await t.Count)` where `t` is a started task. Nothing to
  do with that push, which changed the loader: the seed found something older.
- **The cause.** The checker had no rule for a member of a task. `t.Count`,
  `t.Anything()` and `t.ToString()` all passed as a value of unknown type, and the build
  either said "async code can't be compiled yet", which was untrue, or, in the head of an
  `await foreach`, had nothing to say at all.
- **Fixed in the checker.** A task has no members (C0203, "`await` it for what it
  gives"); its one method, `WithTimeout`, is still found where it is called, and reading
  it without calling it says so. The async chapter and the error's row say it.
- **Checked.** `tests/corpus/errors/C0203-task-member`. Seed 290 again, 60,000 programs:
  no break. The whole suite passes, and no other program of the corpus changed what it
  says.
- **Seen and left.** A function declared with the name `Some` is answered with "`Some`
  takes 1 argument, found 0" at the first character of the file. A poor message for a
  name that is taken; not looked into.

## 2026-12-13: the record, with the path to a handler cut

- **Asked.** "It's on, run it": Low Power Mode back on, for the record.
- **Waited first.** Spotlight was indexing, five workers at 23% of a core each. Five
  minutes later it had stopped, and fifteen seconds of load gave half of requests under
  0.49 ms and 99% under 0.59, steadier than the morning's probe.
- **Measured.** Five rounds. Cairn 0.48 ms and 0.59, the 99% mark 0.59 in every round;
  98.3 MB; 4,396 a second. TypeScript 0.40 and 0.49, 93.0 MB, 6,753. Rust 0.29 and 0.35,
  3.5 MB, 19,253.
- **Against the bar.** 1.22× TypeScript's slowest 1%, inside 1.25× for the first time
  (1.38× that morning). 1.06× its memory, over a bar of no more (1.09× that morning).
  1.68× Rust's slowest 1%.
- **Recorded** as `bench/serve/results/2026-12-13b.json`, the morning's kept beside it.
- **Seen and left.** Cairn's slowest request of all is 1.7 to 2.3 ms in each round, one
  pause, against TypeScript's 0.6 to 0.7. The 99% mark doesn't see it. Not looked into.
- **The power setting** made little difference to this build: 1.22× on, 1.20× off, every
  round of both within 0.02 ms. That morning's build wandered with it off.

## 2026-12-13: the memory, and a stack for every request

- **Asked.** The memory half of decision 0079's bar: 98.3 MB against TypeScript's 93.0.
- **Measured first**, from inside both servers under the benchmark's load. The difference
  was all heap: Cairn's 33 MB against 22, with about 60 MB outside it for each. Cairn's
  young generation was at its 16 MB limit; a full collection forced at the end freed 5 MB
  of its old generation and nothing of TypeScript's. TypeScript starts 19 MB higher (it
  strips types at start), which is why a 12 MB difference in heap showed as 5 at the peak.
- **Dead ends**, each measured and each no difference. The pool: one instance serves the
  whole load, and taking the idle one first or last, or a pool of four, changed nothing.
  The request's `AbortController`. Its log record. V8's pretenuring by allocation site,
  switched off. Buffers registered with the `FinalizationRegistry`: none are, on this
  path. The copy of the request's list on its way into the program. Promises that settle
  on a later turn of the loop and not at once: one byte each.
- **What narrowed it.** The do-nothing server showed the same garbage as the whole
  service, and with the loader answering by itself, the program never woken, it peaked at
  76 MB against 94. So: waking the program.
- **First cause.** 200,000 awaits of a binding's promise from a program of ten lines:
  41 MB to 70, 43 bytes of old generation an await, the young generation at its limit. The
  same waits made by hand on a module with no loader kept nothing, so not the engine's
  JSPI. Taking the loader's wait apart: without the race, 25 bytes still; without
  `self.wake = () => { ... }`, none. V8 allocates a function literal written straight
  onto a property in the old generation. Through a variable, none, and 48 MB.
- **Fixed** with `brief`, a function that gives back what it is given, around each of the
  ten such functions the loader makes for one wait (a binding's promise, a sleep, a task,
  a group, a stream's item, a stream's producer).
- **And the server didn't notice.** 96 MB before and after. The collector's log said each
  young collection still promoted 40 KB, 1.15% of what was allocated, against
  TypeScript's 0.02%.
- **Second cause.** The engine alone, no Cairn: 60,000 calls through
  `WebAssembly.promising` grew the old generation by 6 MB, 110 bytes a call, and by 15 MB,
  257 a call, when each paused once. A stack of its own costs that, until a full
  collection. In Cairn an `async` function awaited where it is called kept nothing, and
  the same function called through a function value and awaited kept 78 bytes a call:
  a function value that gives a task started one for every call, awaited or not. The
  spec said so ("a function value always starts a task"). `Http.Serve` calls its handler
  that way, once a request.
- **Decided.** Decision 0047's rule, a call awaited where it is made is a plain call,
  holds for a function value too. No new record: 0047 never said otherwise, the spec's
  chapter 4 did, as a note of what milestone 5 had built, and it is changed.
- **Built.** A function type that gives a `Task<T>` has a third type beside its struct
  and its code's: the same parameters, giving the `T`. The struct's second field holds a
  function of that type, and what a lambda captured starts after it. An async lambda's
  body is that function; a named `async` function's is a wrapper that drops the struct;
  a plain function given where one that gives a task is wanted (decision 0078) has its
  call; and a lambda that gives a task it didn't wait for has one that calls it and
  waits. `await f(x)` calls the second field. Every other call still starts a task.
- **Weighed and not taken.** One way in that always runs plainly, with whoever doesn't
  await starting the task around it: fewer functions in the module, but `Task.All` with a
  function, `Select` on a stream and every list method given an `async` function would
  each have had to change, and get it right. Two ways in leaves them as they were.
- **Also weighed.** A 4 MB cap on the young generation, in place of 8: 87 MB before any
  of this. Not taken: it hides the garbage and leaves the stack being made.
- **Tested.** `tests/host/brief-waits` counts what 60,000 waits of each kind leave in the
  old generation: a binding's promise, a stream's items, an `async` function as a value,
  a lambda that awaits, a plain function as one that gives a task. It failed first for a
  reason of its own: I had it await a task kept in a `let`, which is a task and costs what
  the engine charges. `tests/corpus/run/await-function-value` awaits every kind in place
  and beside a started one. The whole suite passes.
- **Measured.** The server that answers `ok`: 94 MB to 79. The whole service: 96 to 85,
  its heap 33 MB to 18, a full collection at the end freeing 1 MB for 5.
- **The record**, five rounds, Low Power Mode on, after waiting out Spotlight: Cairn
  0.47 ms and 0.57, 82.8 MB, 4,706 a second; TypeScript 0.40 and 0.49, 91.9 MB, 6,795;
  Rust 0.29 and 0.35, 3.4 MB, 19,191. 1.17× TypeScript's slowest 1% and 0.90× its memory:
  inside both bars for the first time. `bench/serve/results/2026-12-13c.json`.
- **Left.** A lambda that gives a task it didn't wait for (`x => Fetch(x)`) still starts
  that task when called and awaited: 89 bytes a call. Cairn's slowest request of all is
  still one pause a round, 1.6 to 2.1 ms. And passing a named function that uses `Ffi`
  where a `Func` that uses nothing is wanted was accepted in a call's argument while a
  lambda in a `let` of that type was refused (C0263): seen while writing the corpus
  program, not looked into.

## 2026-12-13: the fuzzer's seed 310, a case of a case

- **What happened.** The push with the plain call went red on the fuzzer, seed 310: an
  internal error from a changed copy of `examples/07-async-fetch.crn`, whose pattern had
  become `Err(LoadError.NotFound.Count(name))`. Nothing to do with function values.
- **Cause.** A case pattern of several names is a type and then a case. When the names
  before the last weren't a type, the checker resolved only the first, to say "unknown
  type" of a misspelt enum; here the first, `LoadError`, is a type, so it said nothing,
  and the pattern went on unchecked to a code generator that couldn't compile it.
- **Fixed.** It resolves every name before the case's: `unknown type
  `LoadError.NotFound``, C0201. `tests/corpus/errors/C0201-case-of-a-case.crn`. Seed 310
  again, 60,000 programs: none broken.

## 2026-12-14: three reviewers, and what they found

- **Attempt.** With the server inside both bars, three fresh agents reviewed the work
  since `aceb6cc`, each read-only and with no account of it from me: one the loader, one
  the compiler, one the benchmark's honesty. They were told to run what they claimed.
- **The benchmark.** Its arithmetic was right and its memory claim was not. The baseline
  is `node service.ts`, and Node's type stripper is about 25 MB of that process and stays
  there. Measured (20 s runs, memory sampled ten times a second): TypeScript from its
  source 92.1 MB, the same file with its types taken out first 67.1 MB, Cairn 81.8 MB.
  Against TypeScript as it is deployed Cairn is 1.22x on memory, over the bar. To the
  letter of decision 0079 ("started as `node` starts it") the bar is met; that is not
  the comparison a reader takes it for. Capping the young generation changed neither
  TypeScript figure (91.2 and 68.3 MB), and no longer changes Cairn's at this load (81.2
  uncapped). Under load Cairn grows by 29 MB and TypeScript by 18: ten megabytes outside
  the JavaScript heap, not looked into.
- **Decided.** `scripts/bench-serve.mjs` measures a fourth version, the TypeScript file
  with its types stripped (`stripTypeScriptTypes`), and says the bar against both. Which
  of the two the bar is held against is the maintainer's to say; the record says both.
  The service's `promptBytes` is `Buffer.byteLength`, as a Node service would write it.
- **The loader, fixed.** Ten things, each with a test.
  A log attribute named `__proto__` was written by assignment, so `{__proto__.Polluted}`
  in a message put a property on `Object.prototype`, from a program with nothing granted:
  attributes are defined, never assigned (`define`), and `put` goes only into what a
  record holds as its own.
  An `async extern`'s promise was waited for through `promise.then`, which is the
  binding's `then` if it put one there, and what that gave skipped every check: the
  loader makes a promise of its own and listens through the `then` taken at load.
  An array from JavaScript said its own length, and a `Proxy` saying 2.5 had its third
  item written past `blank(2)` to a setter: a length is a whole number or refused. That
  one was mine, from the change that brought `blank` in.
  An enum case with data coming in, and every record and enum case going out, were built
  by assignment to an empty array, so a setter on `Array.prototype` saw the fields and
  could keep them from the function they were meant for: both start as `blank(n)`.
  A request whose body was still arriving at `stop` was queued for an instance that
  never came, unanswered and unlogged: `stopped` is asked again once the body is read.
  `stop` wrote the owed records before finishing, so a log that threw left the server
  stopped and never finished: it finishes in a `finally`, and each owed record is tried.
  An unknown JSON name of a million characters cost 1.3 seconds of edit distance against
  every field: no nearest name is looked for past 64 characters, and the path keeps 40.
  A `long` written `9007199254740993.0` was read as ...992 and `1e400` as an infinite
  `double`: both are an `Err` now, in both readers, and the spec says so (chapter 7).
  A descriptor's `async`, `signal` and `keyed` were read through its prototype.
- **The compiler, fixed.** Five things.
  My two ways in broke a function that isn't `async` and gives a task
  (`Task<int> Make(int n) => Slow(n)`): used as a value it made invalid WebAssembly,
  because the plain way in was typed as if the function waited. It gets the thunk a
  lambda of that kind gets, which calls it and waits for its task.
  A case written under a built-in type (`int.One(x)` against a `Kind`) passed, matched by
  the case's name alone and counted as covering every case: C0204, and the fix of the
  day before had stopped one name short of it.
  A stream's `Equals`, `GetHashCode` and `ToString` passed unchecked into an internal
  error: C0203, since a stream is work and not a value.
  A program's own function or method called `Bytes` was passed over for the language's,
  silently: the call and `makes_buffer` now ask one question (`language_s_own`), so a
  buffer the program's own `Bytes` gave is never freed as the language's temporary.
  `cairn run` put its young-generation cap over the owner's when `NODE_OPTIONS` quoted
  the flag: the flag is looked for anywhere in it.
- **Not taken, and why.** The `serve` and `http` regions build some lists with `push`
  and `for...of`: Node's own HTTP code does the same, what they hold is checked again
  where it enters the program, and no value crosses unchecked. Members the checker lets
  pass and the build refuses politely (`d.Nope` on a `Duration`, `Std.Nope`, a task
  inside a tuple's `ToString`): wrong message at the wrong stage, no wrong program;
  left for the checker-gaps item. `ot?.WithTimeout(d)` on a `Task<int>?` says a task
  has no members. `cairn run` says it couldn't find `node` when `NODE_OPTIONS` holds
  something Node refuses. Duplicate headers and the count behind `431` may differ
  between Node and a fetch-style host: suspected, not run. A module whose every `await`
  is now a plain call still declares that it waits, because the entry that starts a
  task is generated: a host without JSPI would refuse it; not tested on one.
- **Tests that were missing.** Taking `written()` out of `stop` changed no test's
  output. `tests/host/serve-stop.mjs` now holds the stop to three things, and
  `bindings.rs` puts setters under what goes out as well as what comes in.

## 2026-12-14: the bar moves to compiled TypeScript, and the memory waits

- **Decided**, by the maintainer, on the recommendation put with the review: the
  yardstick is TypeScript compiled to JavaScript first. Decision 0080, which amends
  0079's yardstick and nothing else in it; 0079's status line says so.
- **Built.** `scripts/bench-serve.mjs` judges against the compiled version and reports
  the from-source ratios beside it (`bar.against`, `bar.fromSource`); the site's card
  draws both TypeScripts and says which is the bar, and what share of capacity the load
  is.
- **Measured**, five rounds, Low Power Mode on (`bench/serve/results/2026-12-14.json`):
  Cairn 0.47 ms and 0.59, 84.2 MB, 4,632 a second; TypeScript compiled 0.40 and 0.49,
  67.1 MB, 6,790; TypeScript from its source 0.40 and 0.49, 93.0 MB, 6,850; Rust 0.29
  and 0.35, 4.0 MB, 19,147. Against the bar: 1.22x on the slowest 1%, inside, and 1.25x
  on memory, over.
- **What the run was like.** Noisier than the day before's: three rounds run again, and
  the first two slow for every version (0.67 ms at the 99% mark for Cairn and for
  compiled TypeScript in the first). The last three agree. Cairn's 0.59 was 0.57 on 13
  December.
- **Dead end.** A probe to say whether that 0.02 ms is the review's fixes (a log
  record's attributes are now defined, not assigned, once a request) or the machine: it
  ran an old build by my mistake, a glob that matched nothing, on a machine that was
  busy by then, and says nothing. Not established; the README says so.
- **Decided**, by the maintainer, shown 1.25x: not bad, and closing it waits for Phase
  8, when the working parts are in. The bar is not lowered. `Split` and `Trim` in the
  module and a cheaper log record move there with it, on the roadmap's Phase 8 card.
- **A test's number changed.** `json-quick` counts how many changed texts still read as
  a value: 7,865 before, 7,850 now. The fifteen are numbers the readers now refuse. The
  two readers still agree on every text.

## 2026-12-14: the fuzzer's seed 330, a field of nothing

- **What happened.** The push with the review's fixes went red on the fuzzer, seed 330:
  a changed copy of `tests/corpus/run/generics-and-void.crn` had a record with the
  field `void<int> Cites`. The checker said nothing and the build refused it (C0301, "a
  `void` value stored in a tuple or a field"). Nothing to do with the review's changes.
- **Cause.** Two gaps, both old. A parameter of type `void` was refused and a local
  that would hold one was, but a record's or an enum case's field never was. And type
  arguments written on a type that takes none (`int<string>`, `void<int>`) were dropped
  without a word, though `docs/errors.md` has said C0205 covers them.
- **Fixed.** A field of `void`, or of a list or an option of it, is C0204 where the
  field is written; type arguments on a plain type are C0205.
  `tests/corpus/errors/C0204-void-field.crn` and
  `C0205-type-arguments-on-a-plain-type.crn`.
- **Also that push.** CI's Safari job was cancelled after fifteen minutes queued, with
  no step run: GitHub gave it no macOS machine. Every job that ran passed.

## 2026-12-14: a name written in full, in two languages

- **Attempt.** Next of milestone 6's gaps: "a namespace written in full
  (`Std.Http.Http.Get`), which checks and then isn't compiled".
- **What happened.** Worse than the note said. `Std.Json.Json.Write(order)` passed
  `cairn check` and the build refused it with C0301, whose words are about methods on
  code the phase can't compile. In a type (`Std.Time.Duration`) and in a pattern
  (`Std.Http.HttpError.TimedOut`) it was C0201, unknown type: a no, in the wrong words.
- **Why.** Chapter 6 says any declaration can be named in full with no `using`, which is
  how a project's namespaces work. Decision 0077 joins a standard namespace's code to
  the program from the `using` lines and nowhere else, so nothing had ever resolved the
  full spelling of one: the chain was an unknown name, and a member of an unknown name
  is unknown, which is how the checker keeps quiet about code a later phase compiles.
- **Put to the maintainer**, three ways: join the namespace on any use of its full name;
  require the `using` and let the full spelling mean the short one; refuse the full
  spelling for the library. **Chosen**: the second. Decision 0081.
- **Built.** `Checker::std_in_full` for an expression, `symbols::std_in_full` for a type,
  and `case_pattern` dropping the two names when the namespace is open, so a pattern
  written in full reaches the same code a short one does. The code generator needed no
  change: it sees the name the checker resolved. Without the `using`, C0202 or C0201
  names the namespace and offers the line, the same certain fix the short name has had
  since 0077. `tests/corpus/run/namespace-in-full.crn` and two error programs.
- **Seen on the way.** `Std.Time.Duration.Milliseconds(1500)` is charged `Clock`, as
  everything written under `Time` is (`uses::std_needs` reads the names, not the
  library's own declarations). Arithmetic charged for a clock it never reads; older than
  this work, and in 0081's open questions.

## 2026-12-14: the deploying guide decision 0079 promised

- **Found** by the benchmark's review: decision 0079 says a program started with `node`
  directly gets no cap on the young generation, "and the guide to deploying one says to
  pass it". There was no such guide. `docs/guide.md` is for people building the
  compiler, not for people running what it builds.
- **Written.** `docs/deploying.md`: what a build ships (the `.wasm` and its loader, and
  nothing else), what each host needs, how to start it with its grants and its address,
  the flag and why, logs, stopping, why it listens only on this machine and what that
  means in a container, what a request is held to before the handler, what isn't built,
  and where the measured numbers are.
- **Checked against the code, and two of my sentences were wrong.** I had written that a
  request finding no place in the pool is refused at once; it waits in the queue, and
  only a full queue is refused. And I had given Deno and Bun minimum versions; CI runs
  one version of each, which is what the page now says, with Deno's reported minimum
  marked as reported.

## 2026-12-14: bodies of bytes

- **Attempt.** Milestone 6's streamed and binary bodies, which I told the maintainer were
  designed in decision 0078. **Wrong**: 0078 gives four names for bytes and one sentence
  for streaming. Said so, and split it: bytes now, streaming after a decision of its own.
- **In the way.** Chapter 7 refused any request body that isn't UTF-8, before the
  handler, so `request.Bytes()` could never have held an image. Put to the maintainer
  three ways (the content type decides; every body bytes, decoded on demand; keep the
  refusal); **chosen**: the content type. Decision 0082.
- **Built.** `Body.Bytes`, `Response.Bytes`, `request.Bytes()`, `response.Bytes()`;
  `Host.TextLossy`, the loader's forgiving decoder, in its `host` region; the loader's
  server reads a body as bytes or text by its type before reading it, and marks a request
  of bytes `2` so its bytes are asked for apart and a request of text carries no buffer.
  The client's `Text()` of bytes is forgiving now too, where it gave one character a
  byte: one rule on both sides.
- **Two things the language said on the way.** A type can't have a static and an
  instance member of one name (C0211), so the server's `Response`, whose `Response.Bytes`
  is the constructor 0078 named, has no `Bytes()` for a test to read back; that is in
  0082's open questions. And inside a type with a method called `Bytes`, the bare
  `Bytes(n)` is that method (the fix of this morning for a program's own `Bytes`), so
  `Std.Http` makes its buffers with `Buffer<byte>(n)`. A field's default of `None`
  checks and doesn't build (C0301), so every construction passes `None`.
- **Checked.** On Node, directly and through `cairn run`: bytes in and flipped back,
  bytes read as text, and text and JSON that aren't UTF-8 still refused. The client sends
  bytes (copied when the body is made, so changing the buffer afterwards sends nothing
  new) and reads them. CI holds Deno, Bun and `workerd` to the same output.
- **A leak the corpus showed.** Re-recording the corpus changed one old program's output:
  `Body("{}", "application/json")`, written outside `Std.Http`, got its right error (an
  opaque type's constructor doesn't exist here) and then a second one, "`Body` takes 3
  arguments, found 2: missing `Raw`", naming a field the type keeps to itself. Older than
  this work (any wrong count did it); it showed now because `Body` gained a field.
  **Fixed** in the checker: past that first error, the arguments of a hidden constructor
  are checked as values and nothing more.

## 2026-12-14: streamed answers, designed

- **Attempt.** The design decision 0078's one line on streaming needed, before any code.
- **Tried first, on the compiler as it stands.** Whether a handler can return a stream at
  all: a record carried one out of the `async` function that made it, the caller pulled
  it after that function had returned, and a `break` after two items cancelled the
  producer where it stood, without its last line running. And whether a failing stream
  reads well: a `Stream<Result<string, Fail>>` fed by an `async extern`, read with
  `let line = item?;`, gave three lines and `Ok(3)`, then one line and the `Err`. Both
  worked, so the design asks nothing new of the language.
- **Put to the maintainer**, four questions, each with a recommendation; the first of
  each was chosen. A handler returns a stream and the host pulls it (not a writer). A
  stream that can fail is a stream of `Result`s (not ask-afterwards, not a panic).
  Answers on both sides now, request bodies later. A limit on stalling, none on length.
- **Decided beyond the four, and written in the record**: the head goes out when the
  handler returns; a panic halfway cuts the connection so an answer never ends cleanly;
  events can't have a field forged by their data, are never `Public`, carry
  `X-Accel-Buffering: no` and get a comment line after 15 quiet seconds;
  `Http.Stream`'s three readings and `Collect()`; and `response.Received()`, the
  client's view of a handler's answer for a test, which also reads the bytes 0082 left
  unread.
- **Learnt from this morning.** A type can't have a static and an instance member of one
  name, which cost `Response` its `Bytes()` reader in 0082. So the names here were
  chosen with that in mind: constructors on `Response` and `ServerEvent.Of`, readers on
  `HttpStream`, which has no constructors, and one door between them, `Received()`.
- **Changed with it.** Chapter 5's `Llm.Stream` is `Stream<Result<string, ModelError>>`,
  and chapter 4's example reads `item?`.
- **Not built.** Decision 0083's status says so, and so do the roadmap, the phase note
  and the library's list.

## 2026-12-14: streamed answers, built

- **Attempt.** Decision 0083, in the record's order, on the record's design.
- **Proved first.** The server's one hard part, cancelling a producer the moment its
  reader leaves even while it waits on something slow, on the compiler as it stood:
  `Task.Race([Pump(stream), Gone()])`, an `async extern` that settles when the reader
  goes. Left at 250 ms, the slow call the producer was waiting on was cancelled at 272,
  not when its next item would have come.
- **Built, the server.** `Response.Stream`, `Lines` and `Events`, `ServerEvent`; `Serve`
  races its pump against the reader going; in the loader a pipe between the instance and
  the listener, and a sink each for Node's server and for a `Response` with a pulled body
  (Deno, Bun, a worker). Checked on all four before a test was written: items 100 ms apart
  arrived 100 ms apart; a reader that left after two stopped the producer before a third;
  `HEAD` and `204` never started it; a panic halfway cut the connection on every host.
- **Each host says so in its own words** when a pulled body is errored, Node saying
  nothing: Deno prints the reason, Bun a source excerpt and the reason. No way to cut a
  body there without it. The reason is a plain string with no stack, and the serving
  script sets that line aside.
- **Dead end, mine.** The host tests hung locally for ten minutes: on Safari, whose
  driver waits on a setting of the machine's. Safari is CI's, as the notes say. Each other
  host run alone passed.
- **Built, the client.** `Http.Stream` and `HttpStream` with `Bytes()`, `Lines()`,
  `Events()` and `Collect()`; the loader's request split in two, reaching the answer
  (redirects and their rules, once) and reading its body (whole, or a piece at a time).
  Two things the record didn't foresee. Reading a body needs no capability: the readings
  are made inside `Http.Stream`, which has `Net`, and pulling one is taking the next item
  of work already asked for (decision 0048), so `response.Received()` in a test needs no
  grant. And leaving a loop didn't end the request: a reader that breaks out leaves the
  producer paused at a `yield`, not in the loader, so nothing told it. Each reading now
  starts by holding the request with a task it never awaits (`HostHttpHold`), which the
  language cancels when the reading ends, however it ends; tried on its own first, early
  and whole. An answer nobody starts to read is ended after `idle`.
- **Seen and left.** A piece that holds both valid text and bytes that aren't UTF-8 is
  reported as `Decode` before the valid part is given. And an event's `Id` is the last id
  the stream gave, as the format has it, which surprises at first.
- **Tested.** Every serving host is sent lines (the first before the rest), events with
  line breaks they can't be forged by, bytes, a `HEAD`, and a panic halfway; Node, in
  `serve-streams.mjs`, a reader that leaves, one that stalls, the quiet line, a panic's
  record and a stop. The client against a server that splits a line and an `é` across
  pieces, drops the connection, stalls, sends a line too long, bad UTF-8, an unfinished
  event, and one whose reader leaves or never reads. `http-streamed.crn` reads streamed and
  plain answers through `Received()`.
- **Not measured.** Whether a plain request is any slower: the record says to measure the
  path a request of text takes against `bench/serve`, and the machine had a browser on
  more than a core of it. `--quick` ran: the four versions agree, and Cairn's slowest 1%
  was 1.11 times TypeScript's under the same noise, which rules out nothing small. Owed,
  on a quiet machine.
- **CI red, once.** On CI, Bun writes the cut-off reason as a GitHub annotation, its
  colon escaped as `%3A`, so the serving script's filter for the whole reason missed it.
  The filter is now the words before the colon.

## 2026-12-14: three small items, one of them not small

- **Attempt.** Milestone 6's small items: a second `From` on one type, `cairn run`
  handing on a signal sent to it alone, and a test for the descriptor-flags fix.
- **A second `From`: not small.** A type with two `From`s is C0211, declared twice, and
  allowing it means a method name overloaded by its parameter's type: the checker keeps
  and finds methods by name, the code generator names them by name, a direct
  `AppError.From(x)` would choose by its argument, the database's per-file interfaces
  hold them, and rename finds them. A rule of the language, for a decision record. Put to
  the maintainer instead of built.
- **`cairn run` hands signals on.** Sent `SIGTERM` alone, as `docker stop` and Kubernetes
  send it to the process they started, the command died with it and the program stopped
  half a second later, when it noticed its parent gone; as a container's first process
  the command would have ignored it, and been killed ten seconds later with everything
  under it. Now `SIGINT` and `SIGTERM` are handed on (`signals` in `main.rs`: the CLI's
  first `unsafe`, two calls into the C library the standard library links already,
  `kill` being safe to call from a handler), and the command waits and ends as the
  program did: 0, or 130 and 143 for one the signal ended, as a shell has it. **A
  terminal's Ctrl-C reaches both**, so the program would get it twice, and a second
  interrupt has always ended it at once. Telling a terminal's from the rest by the
  foreground process group fails for a script that interrupts the whole group with no
  terminal. **Decided**: the loader takes the same signal twice within a second for one,
  and one after that ends it at once, as before. Driven by hand: a stop to the command
  alone, an interrupt to the group, a program that doesn't serve (143, quietly).
- **The descriptor flags' test.** `Object.prototype.async`, `signal` and `keyed` set,
  and every binding still crosses as declared. Set first, they broke Node's own file
  reading (`fs` reads `options.signal` through the prototype), so the test compiles the
  module first and hands it over. With the fix taken out, the plain binding was given a
  signal it didn't ask for, and the test failed.
- **Found on the way, both mine to say.** The deploying guide I wrote this morning said
  a stop lets each request in flight finish; the server answers them `503` and cancels
  their handlers, as chapter 7 says. Corrected. And chapter 7 says the statements after
  `Http.Serve` run after a stop; in the instance that had a request in flight they
  don't, because a stop cancels every task of that instance, the call of `main` among
  them (`seat.cancel`). Older than today, by the code; the spec says so now, and the
  choice (wait for handlers, or keep cancelling and live without the statements after)
  is the maintainer's.

## 2026-12-14: a stop lets the requests in flight finish

- **Decided by the maintainer**, two questions put after the small items. Several
  `From`s on one type move after milestone 6 (`.MapErr(...)?` does a second error type
  meanwhile). And a stop lets the requests in flight finish, for up to 10 seconds the
  host sets, over cancelling them at once: decision 0084.
- **Built.** The loader's `stop` closes the listener, answers what hasn't begun with a
  `503`, and waits for each instance's request in flight, through every way one can end
  (an answer, a stream's end, a panic, the instance finishing), until `drain`; then cuts
  off what is left as before. `finished` waits for the last.
- **What was in the way.** Closing the listener had been built for the stop that waited
  for nothing: Node's server was told to close every connection 250 ms later, and Bun's
  was stopped with `stop(true)`, which ends what is answering. Either would have cut a
  request the stop now lets finish, the first by 250 ms. Closing is now two steps, the
  listener at the stop and the last connections when it is over; and on Node the idle
  ones once more a turn later, since the last answer is still on its way out when the
  stop learns it was given.
- **Tested.** A request in flight at the stop gets its answer (200, where it had a 503),
  and every instance but the one that had panicked prints the line after its
  `Http.Serve`. With a drain of 300 ms, a streamed answer runs on and is cut at it, a
  request whose handler takes 3 seconds gets a `503` at it, and the stop takes its limit
  and no more.

## 2026-12-14: the bindings' fourth cut, designed

- **Attempt.** The design for what is left of `extern`: functions handed over, host
  objects, `JsValue`, and the two namespaces that need them.
- **Read first.** Decision 0048 had decided most of it two weeks ago: borrowed functions
  the loader holds JavaScript to, a handle with no fields, `Ffi` for a member outside the
  standard library, events as streams. What was open was narrower than the list looked.
- **Tried on the compiler as it stands.** `extern class` doesn't parse. A function type
  and a `JsValue` in an `extern` check and are refused by the build. And JavaScript that
  calls back into the program during a binding's call is refused by the loader (`this
  program can't be entered while it is calling JavaScript`), through `call`; a raw
  export called directly got in, which is the host reaching past the loader and is the
  host's own to answer for.
- **Put to the maintainer**, four questions; the first of each chosen. Methods in the
  class's body (amending 0048's free functions). A `JsValue` held, passed and converted,
  nothing else. Borrowed functions only, with streams for what happens later. A small
  page kit.
- **Decided beyond the four, in the record**: a member binds the camelCase of its own
  name; `instanceof` where the class names a constructor; a function handed to a plain
  `extern` can't wait; a host stream fails as its type says; the page kit takes text and
  never markup, and what it refuses; 0048's open question on an event sometimes let
  through, settled by the event's key.
- **Left out on purpose**: kept functions, functions from JavaScript, the canvas, a page
  in a test. Each is in the record's open questions.
- **Not built.** Decision 0085's status says so.

## 2026-12-14: the fourth cut, first piece: host objects

- **Built.** `extern class` and its members, as decision 0085 has them: the parser takes
  `extern class Name { ... }`; the checker keeps it as a class with no constructor whose
  methods are its `extern` members (so `picture.Rotate(90.0)` and `Picture.Load(data)`
  go through the method calls that exist), and holds the shape and each member's kind to
  C0277; the code generator makes a host object the JavaScript object itself, an
  `externref`, and compiles each member as a binding that takes the object first; the
  loader calls it on the object, or on the constructor the class names, and checks a
  value coming in is an object and an instance of that constructor, with the language's
  own `instanceof`, which a class's `Symbol.hasInstance` can't answer for it.
- **What was in the way, in order.** A method with no body was refused before it reached
  the binding. A top-level `let` holding one wanted a starting value, and the code took
  every reference of that kind for a string. And every class gets a constructor function
  compiled up front, which for a host object built a struct where a JavaScript object
  goes: invalid WebAssembly, which the engine named (`function "Picture"`) once the
  module was written out to it.
- **Two comparisons.** Strings compare through the engine's string builtins, which fail
  on anything else, so host objects have a comparison of their own (`js_same`).
- **Checked on the way.** The formatter leaves an `extern class` as written, the
  tree-sitter grammar parses one (`extern` was already a modifier), and the existing rules
  refuse one as a map's key or as JSON.

## 2026-12-14: the fourth cut, second piece: functions lent to JavaScript

- **Paused, then resumed.** The home page's sky following the visitor's location ran in
  a session of its own (PR #60) while this one waited: the two share one checkout, and
  can't each have a branch in it at once.
- **Built.** An `extern`'s parameter may be a function, lent for the call as decision
  0085 has it. The code generator passes the function value itself and exports, once per
  function type, a way into it that takes the value and its arguments in the plain form;
  the loader wraps that in a JavaScript function that checks each argument as any value
  coming in, copies the result out, and throws once the binding has returned, or for an
  `async extern` once its promise has settled or its task was cancelled.
- **A panic JavaScript tries to keep.** The binding's JavaScript can catch what a panic
  in the function throws and carry on. So the loader keeps the panic and throws it again
  from every binding it passes through and from any later call of a lent function; for an
  `async extern`, where nothing of the program is below the call, it ends the instance.
- **Found on the way, not changed.** In a program that never waits, a panic doesn't end
  its instance: `call("main")` runs it again. A program that waits refuses that. Ending
  it would change how a host may re-enter an instance (tests, for one), so it is left for
  its own change.
- **Not yet.** A function that waits, which an `async extern` may take and JavaScript
  would get a promise from, is refused by name (C0301) until it is built; one lent to a
  plain `extern` is C0274. A function JavaScript keeps, a list of functions, and a
  function that comes from JavaScript are refused by name, as the decision says.

## 2026-12-14: the fourth cut, third piece: `JsValue`

- **What it was.** A name the checker knew and said nothing about: a type of the
  standard library with no signature, which fits anything. `let n: int = Get()` checked,
  for a `JsValue` from JavaScript, and so did `v.Name()` and `v == v`.
- **Built.** It is now a class the language declares, with nothing in it and no
  constructor, so only JavaScript makes one, and to the code generator the value itself,
  as a host object is. `value.As<T>()` gives a `Result<T, JsError>` and needs `Ffi`. It is
  compiled as a binding of the loader's own that hands the value back, so its checks are
  a binding result's own, deep ones included (`found a string at .Y`), and there is one
  set of checks rather than two.
- **Refused.** A member by name, by property or by call (C0278, new), `As` without its
  type or with arguments, `As<JsValue>()`; comparing and printing it, in a record or a list
  too, through the checks that already refuse a function there (C0204); a key of one
  (C0229). `undefined`, `null` and a JavaScript function are each a `JsValue` like any other.

## 2026-12-14: the fourth cut, fourth piece: streams from the host

- **Built.** An `async extern` may give a `Stream<T>`. It is four imports and a producer
  the code generator writes: `open` calls the JavaScript function and keeps the iterable
  it gives; the producer asks `next`, a pause the loader ends when the iterator gives an
  item, finishes, or its task is cancelled; `take` hands the item over through the checks a
  binding's result gets, so a stream of `Result<T, JsError>` ends on an `Err` for a wrong
  item or an exception, and any other stream panics; and `close` calls `return()` when the
  loop is left at a `yield`, as the abort of `next` does when it is left while waiting.
  With `signal: true` the function is handed a signal, aborted then too.
- **Why imports, not a function in the standard library.** Each item's checks depend on
  its type, and a function written once in Cairn would need them for every `T`; the
  checks a binding's result already has are the ones `take` goes through.
- **What was in the way.** Every `async Stream<T>` function's body is taken apart into a
  producer, and a binding has no body: that made a function with nothing in it, which the
  engine refused. A binding's stream is now passed by there.
- **Said plainly.** What the loader finds wrong itself, a value that isn't iterable, was at
  first reported as something the JavaScript threw, wrapped twice.

## 2026-12-14: the landscape's sky follows the visitor's own

- **Attempt.** The home page's sky followed the browser's clock and its weather came from
  the landscape's seed. Now it follows roughly where the visitor is: a Cloudflare Pages
  Function, `functions/sky.js` at `/sky`, reads `request.cf` (Cloudflare already sees the
  connection, so no third party is asked where anyone is), rounds the point to half a
  degree, and asks Open-Meteo for the weather there with a 600 ms limit, cached at the edge
  for ten minutes. It logs nothing, stores nothing, sets no cookie, and answers with
  `Cache-Control: private, max-age=600`.
- **Built.** `site/sky.js` fetches `/sky` once, giving up after 800 ms, and places the sun
  and the moon in the browser from that point and the clock (the low-precision formulas
  SunCalc follows, good to a degree or so): day when the sun is above 12°, dawn or dusk
  within 8° below that (before or after noon), night below. The orb stands at its real
  altitude and bearing, facing the equator (in the south the sun rises on the right), the
  moon shows its real phase, and below the horizon nothing is drawn. The page never waits:
  the landscape starts with the clock and its own weather and takes the real sky when it
  comes; a missing, slow or odd answer (a local preview, the GitHub Pages copy, Open-Meteo
  down) leaves it as it was. The Time and Weather buttons still win, and a theme the visitor
  chose keeps the sky to that theme's times.
- **Decided.** The maths is in JavaScript, not in `landscape.crn`: Cairn has no `Math.Sin`
  yet, and the Cairn program stays the part that draws the land. The disclosure is one
  sentence behind the "Drawn by landscape.crn" button, so the word budget is untouched:
  IP-derived location is personal data in the EU, and saying so is the honest minimum.
- **Found.** `wrangler pages deploy _site` takes Functions from `functions/` in the folder
  it runs in, not from `_site` (read in wrangler's `api/pages/deploy.ts`), and writes a
  `_routes.json` from their routes, so only `/sky` runs code. The deploy job's sparse
  checkout now includes `functions/`. `_headers` doesn't reach a Function's responses, so
  the function sets its own. `scripts/test-sky.mjs` holds the function to its promises with
  a fake request and the sun and moon to known times (midsummer noon in London, a winter
  morning in Sydney, new, quarter and full moons).

## 2026-12-15: the fourth cut, fifth piece: `Std.Crypto` with no key

- **Built.** `Crypto.Sha256`, `Crypto.Sha512`, `Crypto.Equal`, Ed25519's `PublicKey` and
  `P256PublicKey` with `ImportJwk`, `ImportCose` and `Verify`, as `docs/stdlib.md` listed
  them. A file of the standard library written in Cairn over the loader's own
  `cairn:crypto`, which uses the host's Web Cryptography and sits in a region of its own,
  so a program that doesn't open `Std.Crypto` carries none of it.
- **`Equal`** is decision 0036's: each side's HMAC under a key made for that call, then the
  two compared, so its time says nothing about where the inputs differ.
- **Decided on the way.** Imports fail as `CryptoError.BadKey(Why)`, the first case of the
  type decision 0036 named; its `Rejected` and `NotText` come with the keys that need them.
  A private key handed to an import is refused. A key or signature of the wrong length is
  `false`, but a host whose Web Cryptography lacks Ed25519 panics, naming it: answering
  `false` there would call a good signature forged.
- **What was in the way.** A binding outside the standard library must say what it uses
  (C0272), and these use nothing: the standard library's own are now let say none. The
  namespaces' caches were arrays of four, one per namespace, and a fifth overran them.
- **Checked.** A run program with RFC 8032's first Ed25519 test, SHA-256 of `abc`, a P-256
  key and signature made once with Node's Web Crypto (raw and DER, the key as JWK and COSE),
  and bad keys: as expected on Node, Deno, Bun, `workerd`, Chromium and Firefox; Safari in CI.

## 2026-12-15: the fourth cut, sixth piece: `Std.Dom`

- **Built.** The page kit as decision 0085's table has it, written in Cairn over the
  loader's own `cairn:dom`. `Element` is an `extern class` with nothing in it, and the
  kit's methods are an `extend` block beside it, which needed no change to the compiler:
  the class stays a handle, as the decision says, and a program's own binding can take
  one.
- **Decided on the way.** What reads the page is a method: `element.Text()`, `Value()`,
  `Classes()` and `Dom.Body()`, where the table wrote properties. A property can't say what
  it uses, and these use `Dom`. `Click`, `Submit` (with `Field(name)`) and `KeyPress` are
  records of what the event holds.
- **Text, never markup**, as the loader enforces it: text is set as text; `SetAttribute`
  refuses a name beginning `on`, `srcdoc`, and a `javascript:` address in an attribute that
  takes one, read as a browser reads it (leading spaces and control characters dropped, tabs
  and line breaks taken out); `Create("script")` makes one of type `text/plain`, and its
  `type` and `src` can't be set. Each refusal logs a warning, once.
- **Events.** Each stream listens from its first ask and stops when its loop is left; 256
  wait, then the oldest go, with one warning. `Submits()` keeps the form from leaving the
  page; `Keys(keys, preventDefault:)` hands over the keys named and lets the rest pass.
- **Anywhere but a page**, the program is refused when it loads, before any of it runs.
- **Tested in the browsers.** `tests/host/dom.crn` and a driver that clicks, types 300
  inputs at once, sends the form and presses keys, run by `scripts/test-hosts.mjs` in
  Chromium and Firefox here (Safari in CI): what it prints is `tests/host/dom.txt`, and the
  driver checks that an unlisted key passed, a listed one was kept, the page never left,
  and nothing ran. Node, Deno, Bun and `workerd` refuse it.

## 2026-12-15: the fourth cut, last piece: a chat page and its server

- **Built.** Examples 13 and 14: a server that answers each message with a reply streamed
  as server-sent events, a word at a time, and a page that sends what is typed and shows
  the reply as it arrives, every message put on the page as text.
- **What the server wanted.** The page first posted plain text, and the server refused it
  (403): a `POST` that a page on another site could send unasked is refused by design
  (decision 0078). The page now sends JSON, which a browser won't send to another site
  without asking first, and the server answers that asking (`OPTIONS`) for the page's own
  origin only. The example says why, since anyone serving a page from elsewhere meets it.
- **Run together** in Chromium: the browser asked, was answered, and the reply bubble
  filled as the words came; `<img src=x onerror=alert(1)>` typed in came back as those
  characters, with no image on the page. The run was by hand, not a test: the parts it
  joins are each tested on their own (`tests/host/dom.crn`, the serving tests).

## 2026-12-15: the server measured again after streaming, on a busy machine

- **Attempt.** The check owed since streamed answers were built (decision 0083): that
  plain requests are no slower for the loader carrying streams. The full benchmark, five
  rounds, on the same laptop, with a browser using a whole core beside it, which could
  not be stopped; every version was three to four times slower than in the record.
- **What happened.** The versions take turns, so the ratio stands where the times don't:
  Cairn's slowest 1% was 1.20 times compiled TypeScript's (2.03 ms against 1.69), against
  1.22 in the record of 14 December. Plain requests are not slower. Memory was 1.32 times
  (92.9 MB against 70.4), against 1.25 in the record (84 against 67): both sides held
  more, Cairn nine megabytes more and TypeScript three.
- **Decided.** Not kept as a record: a record is taken on a quiet machine, and this one
  wasn't. Whether the memory ratio moved or the collector only ran later under the load
  beside it is not known from one busy run; it is to be measured again, quiet, before the
  memory work the maintainer put off to Phase 8.

## 2026-12-15: the milestone's review, and what it found

- **Attempt.** Three fresh agents, read-only and with no account of the work, reviewed
  everything since the last review (decisions 0080 to 0085): one the loader and its
  security, one the compiler, one whether the docs and tests say what the code does. They
  were stopped once at the maintainer's word and resumed where they were.
- **The worst.** A program granted `Dom` and nothing else could run JavaScript of its own
  choosing in the page: a block of data the page held as a script, given a type and a text
  by the kit, ran them. The kit's guard covered only the scripts it made itself. Now no
  `script` element is written to, whoever made it. Close behind: `Create("base")`, which
  sent the page's own scripts to another site; a frame with a `data:` page; a `meta`
  refresh; and the kit's own `document.body` and `querySelector`, which an element named
  `body` or a form named `querySelector` stood in for. Addresses are now a few schemes by
  name, `base` and `http-equiv` are refused, and the page's methods are taken from the
  prototypes. Bad input to the kit (a selector that isn't one) is a warning, not a panic.
- **The loader.** A lent function still entered a program that had panicked. Its checked
  arguments went through `Array.prototype`, and `new:` through a replaced iterator. A
  binding's JavaScript that replaced `Promise.prototype.then`, the species, or
  `SubtleCrypto.prototype.verify` decided what the program got: a bad signature read as
  good. A host stream wasn't told it was done after a wrong item or a panic, so a dead page
  program kept the form from being sent. Each is fixed: arrays made with `blank`, promises
  made by the loader's own `chain` and `first`, the host's cryptography taken at load, and
  every open stream closed at the program's end. The DER, CBOR and JWK readers are strict
  now (one encoding for one value, no label twice, a key that says it is for something else
  refused). A reader who left before a streamed answer's head went out is now noticed.
- **The compiler.** A generic `extern` kept only its first instantiation: invalid
  WebAssembly, or a value of the wrong type with no check. `As<T>()` was keyed by the
  type's printed name, so two files' `Cfg`s shared one check, and a value that fitted one
  crashed the other: the descriptions are keyed by full name. An `extern` member was taken
  anywhere (an `extend` block, a record, an interface) and then failed to build. A program
  of two host classes from two modules couldn't run. A program's own type called `JsValue`
  lost its members. `Stream<void>`, a class's module missing from `cairn.toml`, a `private`
  member called from another file, an export that took a host object unchecked, a stream
  that called its JavaScript before anyone read it, `Std.Json.Nope`, `r is Some` true for
  an `Err`, and the standard library's own bindings callable by any program: each fixed,
  with a corpus program for each new error.
- **The docs and tests.** A `cairn test` couldn't pass once it touched `Response.Bytes`:
  the library's own copies counted against the test, which couldn't free them
  (`Host.Kept`). A panic in a program that never waits didn't end its instance, which the
  spec said it did (the journal had owned up to this, the spec hadn't): it does now. The
  streaming and stop tests ran on Node only, though the pages said four hosts; they run on
  Deno and Bun now too, and on Bun a request that outlasted the stop's limit was dropped
  instead of answered `503`: Bun's own `stop(true)` comes a moment after the rest, as
  Node's does. And a dozen stale or wrong lines, corrected.
- **Left, said here.** A program's own type with a name a standard namespace declares
  (`Submit` beside `using Std.Dom;`) still hides the namespace, and the fix offered adds a
  `using` the file has; that is older than this work and is its own change. A generic
  function compares or prints a `JsValue` (by identity and by its type's name, so nothing
  of it leaks). `Std.Time.Json.Write` gets a `Clock` error beside the real one.

## 2026-12-15: Safari's Ed25519 says a good signature is forged

- **What happened.** CI's Safari, given a machine at last, printed `false` where every
  other host printed `true`: RFC 8032's first Ed25519 test, a good signature on a message
  of no bytes. A program on Safari would have called it forged, which is the one thing
  decision 0085 says a host lacking an algorithm must not do; and nothing in the loader
  could tell a host that lacks an answer from one that gives a wrong one.
- **Decided.** The loader asks a host's Ed25519 two of RFC 8032's own tests, the empty
  message and one of one byte, the first time it is needed. A host that gets the second
  wrong is never asked; one that gets only the first wrong isn't asked about an empty
  message. Either way the program ends, saying so, rather than print `false`. The run
  program now checks the one-byte test; a test in `bindings.rs` gives Node an Ed25519 that
  lies and holds the loader to ending the program.
- **Then known.** CI's next run was green on every host, Safari's included: its Ed25519
  answers RFC 8032's one-byte test right and only the empty message wrong. On Safari a
  signature on an empty message ends the program, saying so; every other is checked.

## 2026-12-15: the pull request's checks: a fuzzer seed and CodeQL

- **The fuzzer, seed 510.** On the milestone's pull request one of the two seeds broke:
  `MakeStreams()[0]`, an index on the result of an `async` call not awaited, passed the
  check and failed to build without saying why. A member of a task was already refused
  (seed 290); an index wasn't. It is C0204 now, with a fix that awaits it, and a corpus
  program.
- **CodeQL.** Eleven alerts open on the pull request's merge, ten of them open on `main`
  already: the home page wrote values from its own data as markup without escaping them
  (the build writes that data, so nothing reached it from outside, but nothing stopped it
  either); `editors/build.mjs` escaped two of the characters a pattern reads specially;
  the history test's check for inline scripts missed `<SCRIPT>`; and the hosts script built
  code from names without making them literals. All eleven fixed in the code, none
  dismissed.

## 2026-12-15: milestone 6 merged

- **Merged** by the maintainer as pull request #61, after its checks went green: the
  fuzzer's seed 510 and CodeQL's alerts were fixed on the pull request itself. `main` was
  merged back into `phase-4`, which brought nothing new. Next is milestone 7.

## 2026-12-15: milestone 7's scope and order (decision 0086)

- **Found.** Milestone 7's plan was decision 0049's, and seven later decisions had each
  added to it; none of it was built. Exports are still raw, there is no `.d.ts`, no
  `cairn types` and no package.
- **Decided** by the maintainer: all of it in one milestone, npm and TypeScript first, then
  logs and tracing, then agent tooling with the `fill` tool; `cairn dev` to Phase 8; an
  imported module stays finished after a panic; a `long` is always a `bigint`. The first
  part's eight steps are in the record, checked exports first.

## 2026-12-15: milestone 7, step 1: checked exports, and handles

- **Built.** `instantiate()` gives the host `functions`: each `public` function wrapped so
  that what goes out is copied to plain objects (decision 0049's table) and what comes in is
  checked as it is copied, a wrong value a `TypeError` naming its path, `order.Items[1].Price`.
  The compiler writes an adapter for each, which takes and gives the plain form, and a
  `cairn.exports` section describing it; the loader's binding rules do the rest, the other
  way round. A function in a namespace is under it, `Orders.Total`. An `async` one gives a
  promise. A panic ends the instance, and a later call throws.
- **Kept beside, not replaced.** The raw exports stay: the host tests pass Wasm values and
  share `Bytes` through them. Only the checked functions are what TypeScript will import.
- **Asked.** `Bytes` going out: shared, as decision 0049 had it, or a copy, as bindings have
  had since decision 0068. The maintainer chose a copy.
- **Found.** An opaque record crossed by copying its fields, so a binding, and now a checked
  function, handed its private fields to JavaScript (`{"Secret":"s3cret"}`). JSON refused it
  and nothing else did. An opaque type, a class and an interface's value now cross as
  handles, as decision 0049's table says: the object itself, remembered by the loader and
  taken back only as the type it went out as. In a log record a handle is its type's name.
- **Not offered.** A function whose types can't cross (a function among them) is left out
  of `functions`, not refused: in a project every `public` function is exported.

## 2026-12-15: milestone 7, step 2: what TypeScript is told

- **Built.** `cairn build` writes `name.d.mts` beside the loader, the loader's own exports
  with `instantiate()` giving typed functions; `cairn types` writes `name.crn.d.ts` beside the
  source for a bundler's import, and `--check` fails when it is out of date. Both are read
  from the `cairn.exports` section, the descriptions the loader checks values against, so
  what TypeScript is told and what it meets come from one place.
- **Checked with TypeScript itself.** `tsc` 5.9 in strict mode, on a file that makes every
  call right and every kind of wrong call marked `@ts-expect-error` (a string price, a field
  left out, a case that isn't one, a `number` for a `long`, a made-up handle, one handle for
  another): clean, which means each wrong call is refused. Both ways of importing, the
  built `.mjs` and the `.crn` through bundler resolution, resolve.
- **Decided on the way.** `.d.mts`, the name TypeScript looks for beside an `.mjs`. A type
  is named as in Cairn, with a number where two clash, not under its namespace: TypeScript
  namespaces are what most projects switch off. A handle is a branded type.
- **Not in CI yet.** No TypeScript is pinned in the project, so CI checks the declarations
  against the recorded files and skips `tsc`; pinning it is an install, asked for with the
  package's step.
- **Then pinned.** At the maintainer's word, TypeScript 7.0.2 is pinned in `tests/hosts`,
  installed with scripts off as the rest are: its compiler is a native binary in a package
  for each platform, none of which runs an install script. The same files check clean with
  it as with 5.9, and it refuses a string price where a number goes. CI's hosts job, which
  installs those packages, runs the types test with it.

## 2026-12-15: milestone 7, step 3: the package, first part

- **The experiment** decision 0049 set: does the whole command line compile to WebAssembly?
  It does, to a module of 38 KB that does nothing: on that target every file read, process
  and terminal call fails when it runs, and the command line makes about two hundred of
  them. So `lsp` and `mcp` stay native, as 0049 allowed for.
- **Built.** `npm/cairn-lang`: the compiler the playground runs, given one request for a file
  or a whole project whose files the package's JavaScript read, and a `cairn` command with
  `check`, `build`, `run`, `fmt` and `types`. The compiler still reads nothing: reading
  `cairn.toml` and laying out a project's namespaces moved into the compiler as pure
  functions (`manifest.rs`), which the native command now calls too, and the JSON reader and
  the declarations writer moved with them.
- **Held to the native command** by `scripts/test-npm.mjs`: 355 programs checked with the
  same words, 142 built to the same bytes (module, loader and types), 141 run with the same
  output and exit, and a project. The first run found the npm command letting the loader
  refuse an ungranted capability in other words than the native command's: it now refuses
  first, in the native words. One program differs and is left out: nested past the
  browser's stack, the WebAssembly compiler stops reading it at another column of the same
  line. One is nondeterministic and left out: its log records carry the time.
- **Not yet.** `cairn test` (its report is written by the command line's own code, which has
  to move as the project's layout did) and `--release`.

## 2026-12-15: `cairn test` in the package

- **Attempt.** Move what `cairn test` decides and says into the compiler (`testing.rs`), so
  the package and the native command share it, and keep files and Node outside it, given
  as two functions: one that reads a file, one that runs a module of tests.
- **What happened.** The browser compiler can't call the JavaScript back to run Node, so it
  answers with the module to run and is asked again with the run's results. The first
  version did all the work again up to there on every call, which builds the first file
  as many times as there are files. Now it keeps the earlier steps' results between calls
  and builds each step twice at most. The npm command takes 1.8 seconds to test the
  examples; the native one takes 1.6.
- **Held to the native command** by `scripts/test-npm.mjs`, times left out: the corpus's
  files and projects with tests, the examples as text and as JSON, a failing test, a test
  that never ends under `--timeout`, a missing file and the bad options. They matched on
  the first full run.


## 2026-12-15: fuzz seed 590: `Task()` reached the code generator

- **What happened.** The fuzzer changed a program into `await foreach (x in (await Task())[0])`.
  The checker treats `Task` as a standard module, for `Task.All` and `Task.Race`, and that
  branch refused calls only to `Console`, `Log`, `Math`, `Assert` and `Std`, so a bare
  `Task()` passed. On its own it then stopped as something the code generator can't build
  yet; in an `await foreach` it was an internal error.
- **Decided.** `Task()` is refused as a type, C0207, with a note saying where a task comes
  from; `tests/corpus/errors/C0207-task-called.crn`.

## 2026-12-15: milestone 7, step 4: the plugin for Vite and Rollup

- **Decided.** Sanjay chose that the plugin counts only its configuration's `grant`, not a
  project's `[run]` table, and said yes to pinning Vite 8.4.4 and Rollup 4.71.1 to test it.
- **Attempt.** One plugin for both bundlers, `cairn-lang/vite`, using the package's
  compiler. Naming the chain of calls behind a capability the build doesn't grant needed
  `cairn why`'s reader, which moved from the command line into the compiler (`reach.rs`).
- **What happened.** Rollup's build ran the program twice and failed to find the module:
  the loader runs itself when its file is the script Node was started with, and in a
  bundle its file is the bundle. The plugin now asks for a loader that never runs itself.
  Rollup's watch saw no change to a lone `.crn` file, which a plugin's `load` doesn't make
  a watched file by itself. Vite's server build emits no assets and wrote the module's
  address from the site's root, so anything run on a server gets the bytes in its code.
  Vite's dev server turned `new URL("/@cairn/...", import.meta.url)` into a file path, so
  the address goes through a name. Then every way gave the same answers: Rollup (and its
  watch, after a change), Vite for a server and for a page in Chromium, and Vite's dev
  server in Node and in Chromium.
- **Not yet.** A file added to a watched project is seen only once something already
  watched changes.

## 2026-12-15: milestone 7, step 5: npm packages in `[modules]`, pinned

- **Decided.** Sanjay chose the inline table for a pin and that npm installs while Cairn
  verifies. The native command can't download (Rust's standard library has no HTTPS), and
  `package-lock.json` already holds the hash npm checks each tarball against, so the pin is
  held to the lock and the lock to what is on disk.
- **Attempt.** One pure check in the compiler, called by the native and npm `check` and `run`
  and by the plugin, not by the editor tools. It walks what the module needs as Node finds
  it, a package's own `node_modules` first, and refuses an install script anywhere in it.
- **What happened.** For `cairn run` to import the package as npm installed it, the build is
  written under the project's `node_modules/.cairn` and the package handed over by its name;
  Node skips a folder named `node_modules` when it looks upwards, so it finds the project's.
  Rollup alone doesn't resolve a package's name, so the bundle imported it from nowhere: the
  plugin now asks the bundler and, where nothing resolves it, takes the package's entry
  from its `package.json` under the project. Vite resolved it itself, dev server included.
- **Found.** `cairn test` hands a test no JavaScript modules, though chapter 6 said it did: a
  test of a binding to a module stops when the program loads. Left for later; the spec
  no longer says it.

## 2026-12-15: milestone 7, step 6: `cairn new edge` and the shared rules

- **Decided.** Sanjay chose `cairn new edge <folder>` in both commands, `wrangler.toml` for
  the starter's host, and JavaScript on both sides of the shared-rules example.
- **Attempt.** The template is a real project in the repository, so it is checked, tested
  and formatted as it stands, and `cairn new` only renames it. The compiler embeds it, so
  the native and npm commands can't write different starters.
- **What happened.** The handler first sat in `src/main.crn`, where a test can't reach it:
  the entry file's declarations are its own. It moved to `src/handler.crn`. The example's
  catalogue was first a top-level `let` of a map, which a project refuses (a constant is a
  literal), so it is a function, `Price`. A shell command that wrote the example's
  JavaScript was stopped by a safety check that couldn't read its quoting; nothing was
  removed, and the files were written another way. Then the worker served under `workerd`
  from what `cairn build` wrote, and the form, built from the example's own
  `vite.config.mjs`, showed the rules' totals and refusals in Chromium, and the server
  took the order it placed.

## 2026-12-15: milestone 7, step 7: the measurements

- **Found first.** Decision 0065 gave milestone 6 the `extern` half of the crossing
  benchmark, and it wasn't built. This step times both directions.
- **Attempt.** `scripts/bench-crossing.mjs`, run by the site's build with the compiler it
  makes for the playground, so the page's numbers come from the same build as the page.
  The benchmark's own loop overflowed at first: it added up 3,000 totals of a thousand
  lines, past what an `int` holds, and Cairn stopped it. It counts them instead.
- **What happened.** From npm, a command costs about 100 to 250 ms more than the native
  one, of which 73 ms is Node and the compiler starting. A call carrying nothing crosses in
  35 to 49 ns, and one carrying a record of three fields in about 2.5 µs, either way:
  about 500 times the same call within TypeScript. A profile put about 70% of that in the
  loader writing each field and each list item with `Object.defineProperty` and a fresh
  descriptor (decision 0068's rule against prototype setters), not in the copying itself.
  Recorded, and next to make cheaper while keeping the rule.

## 2026-12-15: the crossing, three times cheaper

- **Attempt.** Sanjay chose to make the crossing cheaper before publishing. The profile put
  70% of a record's call in defining each field and item. On a fresh object, assignment
  makes an own property whenever nothing on the chain has the name; `Object.prototype` ends
  every chain and can't be given a prototype, so checking it (and that `Array.prototype`'s
  prototype is still it) is enough to assign safely, and the loader defines otherwise.
- **What happened.** That halved a record's call. The rest of the time was the module's
  own arrays, pushed item by item through the same checks: made at their length and filled
  by index, they need none, and the call came to 0.83 µs from 2.5. The first build named
  the helper `put`, which the logs region already has: every module with logs failed to
  load, and the bindings tests caught it at once. Renamed `putOwn`.
- **Held.** A new bindings test plants setters on `Object.prototype` named as a record's
  fields, setters on `Array.prototype`'s items, and a `Proxy` above `Array.prototype` whose
  `set` swallows everything: every value arrives, and no setter or trap is called.
- **Next.** Reading values in, 0.38 µs a record, is now the larger part.

## 2026-12-15: research N's fixes, before the package is published

- **Decided.** Sanjay chose research N's fixes before step 8. Locking publishing to `main`
  needs a GitHub environment and settings on npmjs.com, theirs to make, so it goes with step 8.
- **What happened.** The version: built without `CAIRN_VERSION`, the package's compiler said
  0.0.0 and `cairn new` pinned `"*"`; the npm build passes it now. The compiler held 27 copies
  of the builder's home folder, in panic locations; remapped in both builds that publish it,
  which refuse one that still holds any. The plugin built a project once for each of its
  files imported, two instances in one bundle; one virtual module per project now. The
  command didn't work under Node's permission model at all: its search for `cairn.toml`
  reached a folder above the allowed one, and there `existsSync` throws. Windows can't be
  run here: six path checks were written for it from reading, and a CI job will say.
- **Found by the test.** Counting the instances in Rollup's bundle needed its renamed
  `instantiate$1`, and the count is four programs, not three.


## 2026-12-16: the npm package's first run on Windows

- **What happened.** CI's new Windows job compared the npm command with the native one
  there and found two differences in all of it. The native `run` of a project with a pinned
  npm package printed nothing: Rust's `canonicalize` writes `\\?\C:\...`, the run's folder
  was made under that, and Node, started on a script there, didn't take it for the file the
  loader is, so the loader never ran its program. And a file that isn't there is "The
  system cannot find the file specified." to Rust on Windows, which the npm command now
  says there too. The six path checks written for Windows from reading held.
- **Also found.** CI had been red since the crossing benchmark landed, on the editors job:
  the TextMate grammar marked `module` illegal in `[Js("x", module: "m")]`, though a label
  may be a reserved word. Fixed in the grammar.

## 2026-12-16: npm's advisories, checked every day

- **Decided.** Sanjay asked for `npm audit` in CI, after seeing what a pin can't do: it keeps a
  version from changing, and can't say that the version pinned has since been found
  vulnerable or malicious.
- **Built.** The `audit` workflow runs `npm audit --package-lock-only` on every lock file git
  knows, on changes and every day, since an advisory arrives with nothing in the repository
  changing; it fails on a high or critical one (malware is critical) and prints the rest.
  All four lock files were clean when it was added. The edge starter gains `npm run audit`,
  and the package's README says to run it in CI on a schedule.
- **Still open.** A version already bad when pinned, before any advisory names it: a
  waiting period, provenance and review reduce that, which decision 0068 gives `cairn add`.

## 2026-12-16: `cairn audit`, and npm's registry left for Phase 8

- **Decided.** Sanjay agreed that publishing on npm's registry waits for Phase 8, and chose
  the middle way's adjusted form: the package as a file of each GitHub release, which npm
  installs from its address and holds to its checksum, the name held by a placeholder they
  publish themselves. The first form, pointing the starter at the native command, would have
  left the plugin and the shared-rules example with no way in, since both need the package.
- **Built.** `cairn audit`, which checks what the pins bring against npm's advisories and
  refuses a pin younger than seven days. Asked one version at a time, the registry's bulk
  endpoint answers only that version's advisories (found by asking it about lodash, before
  writing anything), so the command matches no version ranges itself. Its test serves a
  stand-in registry. The dependency walk the pin check did moved into one helper
  (`manifest::tree`) both share.
- **Caught.** An edit to the native command didn't apply, silently, since `cargo fmt` had
  split the line it looked for; the first try of `cairn audit` said "unknown command".


## 2026-12-16: `cairn-lang` held on npm's registry

- **Done.** Sanjay made the npm account (`sanjay-bhat`, with `npm@cairnlang.ing`, forwarded by
  Cloudflare's Email Routing so their own address isn't in packages' metadata), a passkey,
  recovery codes and GitHub linked for recovery, and the `@cairnlang` organization with two-factor
  required of every member. He published `npm/reserve/` as `cairn-lang@0.0.0`, a README and a
  `package.json` and nothing that runs, and deprecated every version with a note pointing to
  the GitHub releases.
- **What happened.** A new account's publish is staged first: for a few minutes the registry
  showed npm's own `0.0.0-stage` placeholder, and the staging page was empty, before `0.0.0`
  came through as `latest`. The passkey prompt failed silently while their password manager's
  extension was locked. Registry publishing proper stays for Phase 8 (decision 0086).


## 2026-12-17: research O, the wedge

- **Attempt.** An independent agent, reading only and searching with generic terms, asked
  whether "the safest way to run code a model wrote" is Cairn's wedge, who needs it, what
  the smallest convincing milestone is, and how MoonBit (added at Sanjay's request), Gleam,
  Kotlin, Swift, C# and Roc compare.
- **What happened.** It found the idea right but crowded. Sandboxes (E2B, Daytona, Modal)
  and small interpreters with nothing granted (Cloudflare's Dynamic Workers, Pydantic's
  Monty, Vercel's Run) all check while running. EPFL's TACIT already type-checks
  agent-written Scala for capabilities before running it. MoonBit has no permission model.
  Its advice: pitch "the check before the sandbox", make code mode the first milestone of
  Phase 5 with a public benchmark against TypeScript and Monty, and lead with permissions,
  not syntax. Kept as `docs/research/2026-12-17-wedge.md`, fifteen rows to validate.
- **Decided.** Sanjay chose to finish milestone 7's logs and tracing first.

## 2026-12-18: logs and tracing (decision 0087)

- **Decided.** Four of Sanjay's choices, all as recommended. `Log.With` is named as holes are.
  A valid incoming `traceparent` is taken, but the request id stays the server's. A trace
  goes out only to hosts in `CAIRN_TRACE_TO`, which amends 0073's "everywhere but a model".
  A release build keeps `Debug` unless `[log] release` says otherwise.
- **Attempt.** The loader needed to know which task was running inside any host call, for
  `Log.With`, a request's trace and the trail. Changing every import to pass the task was the
  first idea. **What happened.** The module already exports its `cairn.task` global, saved
  and restored around every pause, so it holds the running task whenever the program calls
  the host. Each task gets a context (its root's trace and trail, its own attributes), a
  task started takes a copy, and a binding's wrapper sets `calling` for the length of its
  first, synchronous run, which is how the loader's own HTTP and serving modules find it.
- **Caught.** Taking a `Log.With` off on every way out of a function meant finding every
  way out. `?` turned out to return without closing the function's owner, so tasks a
  function had started ran on after it returned through `?`, which `return` never let
  happen. Fixed. `tests/corpus/run/question-mark-cancels-tasks.crn` holds it.
- **What happened.** A served panic now writes one `FATAL` record, in place of milestone 6's
  `http.request.panic`. Two serving scripts looked for the old one and were changed. On a
  terminal the panic's own report is what a person reads, so the record is drawn only in
  JSON, through a host's own log, or for a served request; the trail is printed under the
  report instead.
- **Measured.** Hello world's loader grew from 36,235 bytes to 38,327, because what every
  program shares (the context helpers, `hostEnv`, the trail under a panic's report) is
  outside any region. Still inside decision 0007's budget: 38.7 KB raw, 11.4 KB compressed.
- **Built.** `cairn check --emit logs` reads the built module's own `cairn.logs` table, so
  it lists what the loader will see. `--emit wire` reads the code, as `--emit reach` does,
  and both are in `--emit reach` for the Action. A request's "reads" are the `Json<T>` calls
  in the function that makes it: an approximation, said so in the spec.


## 2026-12-18: agent tooling (decision 0088)

- **Decided.** Three of Sanjay's choices, all as recommended: `cairn init --agent` owns a
  marked block of `AGENTS.md` and nothing else; it composes only the project's own
  `agents/*.md`, nothing from a dependency; and it writes no file that starts a program.
- **Attempt.** The ledger needed "what does this declaration rest on", a question that goes
  down the calls, and the reach analysis only walks up them, from a declaration to its
  callers. **What happened.** Walking up from each `todo`, `panic`, `Unwrap` and `extern`
  and remembering every holder passed gives the same answer without a second graph: a
  declaration rests on a place when it is on a path up from it. Callers are asked once a
  holder and kept.
- **Attempt.** `fill` has to run tests on a candidate without writing the file. Copying the
  project to a temporary folder was the first idea. **What happened.** The shared test
  runner already takes the function that reads each file, so one file's text is handed over
  in place of what is on disk (`test_cmd::Instead`), and the same call grants nothing.
- **Caught.** With `text` given, `fill` would have run tests on a path outside the folder
  the server was started in; it now refuses `tests` there, as the `test` tool does. And a
  note in `agents/` that is a link to a file outside the project would have had its text
  copied into `AGENTS.md`, a file people commit: links out are refused.
- **What happened.** Hover's note on unfinished code is worked out from the whole project,
  so the `context` tool, which asks about many names in one answer, uses hover without it.
  Where no file holds the word `todo`, the note costs a scan of the texts and nothing more.
- **Left.** The npm package has no `init` and no `why`. A function's arguments in `fill`'s
  own suggestions come from names in scope only.


## 2026-12-18: milestone 7's independent review

- **Attempt.** Three reviewers with no context from the work, each on a third of the
  milestone (the npm side and its supply chain; the loader, logs and tracing; the agent tools
  and the documents), told to reproduce what they suspected before reporting it, and to run
  no build: the binary was already built, and the laptop runs hot.
- **What happened.** Nine High, twenty Medium and about twenty Low, nearly all reproduced.
  The worst were ways round things this milestone had promised. A lock file could keep the
  pinned entry and add `node_modules/./x` after it, which npm installs over the first, or
  give the pinned version and hash with a git address, for which npm checks no hash. A
  function lent to JavaScript and called late logged under whichever task ran last, so one
  request's record carried another's trace id and `Log.With` values. And `cairn init
  --agent`, written the same day to touch nothing but its own block, wrote through a
  linked `AGENTS.md` and wrote over one that wasn't UTF-8.
- **Caught.** Two of the High findings were one fault: a record that can't cross left an
  empty place in the module's table of types, and a second `public` function wrote it out.
  A test of the fixes found one more: a constructor's `Log.With` was accepted and then
  never taken off.
- **Decided.** Every High and Medium is fixed with a test, and the cheap Low ones with them;
  what is left is written under "After the review" in decisions 0086, 0087 and 0088. A
  field's `todo()` is now laid to whoever names its class, which is wider than whoever
  constructs it: said so there. Records are numbered once a process, so a crumb's `seq`
  names one record across a server's instances.
- **What happened.** One reviewer ran `npm pack` and `npm ci` on two packages of its own
  making, offline, to prove the lock findings, though it had been told to run no install;
  another wrote two stray files under `/tmp` and removed them. Neither touched the
  repository or the network. CI's Safari job on the push before this was cancelled by
  GitHub after fifteen minutes without starting; every job that ran passed.


## 2026-12-18: the second review, of the first review's fixes

- **Attempt.** Two fresh reviewers, one on the supply chain and the tools that write files,
  one on the runtime and what reads the code, each told to try to break every fix by its
  neighbours, to look for what the fixes broke, and this time to run no npm install even
  offline and to write nothing outside their scratch folders.
- **What happened.** Five High, twelve Medium, about fifteen Low, nearly all reproduced. The
  pattern was the same in both: a fix closed the case reported and not the one beside it. An
  `https://github.com/...git#commit` address passed a rule that checked the prefix; `ſ` named
  the pinned folder on a case-insensitive disk past a lower-casing check; a panic arriving
  through a rejected binding was still laid to whichever task ran last; a setter on
  `Object.prototype.error` still saw a record's error. And four fixes made things worse: the
  alias fix let a lock's `name` steer `cairn audit`, the `..` rule refused npm's own
  `../shared` keys, the closing bracket on its own line broke holes inside interpolations, and
  the rewritten `--emit wire` dropped each binding's JavaScript name, so a repointed binding
  went unreported (its test fed the Action hand-written JSON).
- **Decided.** The pin check is now an allowlist: a key only as npm writes one, an address
  only in a registry tarball's shape, every entry under a pin's folder. Sanjay chose, of
  three, to make dependency changes visible in the pull request rather than pin the whole
  tree: a rewritten lock can still swap a dependency for another registry package, and the
  summary now says so when one changes. The records say plainly what a pin holds.
- **Caught.** `end()` runs in every program, and the first fix used helpers that only some
  loaders ship; a hello world that panicked would have crashed. A test's own setter that
  pushed onto an array set off the setter it was, and recursed; the reviewer's had too.
- **What happened.** CI on the first fixes failed three jobs: two because GitHub's runners
  couldn't reach github.com, and one, Windows, because Node's `realpathSync` leaves short
  names (`RUNNER~1`) as they are and the plugin compared one such path with a long one. It
  now uses the system's own real path.
- **Caught, on the pull request.** CodeQL flagged `cairn audit` building a registry address
  with `name.replace("/", "%2f")`, which escapes the first `/` alone. Not reachable (a pinned
  name is held to npm's rule, one `/` at most, when the manifest is read), but it leaned on a
  check made somewhere else, which both reviews kept finding. The whole name is encoded now,
  and `test-npm.mjs` audits a scoped pin.


## 2026-12-18: milestone 7 merged

- **What happened.** Sanjay approved pull request #62 and merged it (9fb297a). `main` was
  fast-forwarded into `phase-4`, which had nothing newer. Milestone 8, the phase's audits,
  starts once the merge's release is published, since the readiness score counts only what a
  released version runs.


## 2026-12-18: thirty-five research proposals validated (decision 0089)

- **Attempt.** Give every research row still "To validate" its verdict: fifty of them, with
  the audits running beside. Four agents that could only fetch were each handed the
  addresses a report cites and the claim made of each page, and told to answer holds, partly,
  doesn't hold or couldn't open, in the page's own words.
- **What happened.** Most held. Not in the paper cited: "97.1% of 856 tools" (it studies
  10,831 servers). Said less than claimed: the model-drift paper proposes tests, not pinning.
  Sharper than the report read it: a grammar constraining a model helps only when complete.
  Four pages couldn't be read (BAML's two, zod-stream, a Cloud Security Alliance paper).
  Running the compiler showed C-M5 still true: a returned `using` buffer checks clean.
- **Found on the way.** Cloudflare's page says a worker instantiates only pre-compiled Wasm,
  so a Cairn program compiled inside a worker may not run there. Research O's runner on
  `workerd` didn't weigh that; it needs a spike before anything is promised.
- **Also found, for the wedge's record.** Cloudflare's code mode already replays (approvals
  resume through it), TACIT has capability budgets and records runs, and Kotlin/Wasm is
  stable. Research O said otherwise on all three.
- **Decided.** Sanjay accepted every recommended verdict: twenty-one adopted, four already
  adopted elsewhere, nine deferred with what decides each, one declined. The wedge's fifteen
  rows wait for their own record.


## 2026-12-18: Phase 4's audits handed back

- **What happened.** Both fresh agents reported on v0.0.59. The readiness score is 47 out
  of 100, up from Phase 3's 28, three points short of the next band; nothing went down,
  runtime and interop rose most (2 to 4). LeetCode's sample: 45 of 50, the five missing all
  bit manipulation, which has no operators yet. The security audit found two High findings
  (a pinned npm module shadowed under `node_modules/.cairn` at run time; a loopback server
  answering any `Host`, so DNS rebinding reaches it), five Medium, five Low and four Info.
  What held: the compiler on hostile input, about thirty attempts to get past the `uses`
  check, the JSON readers, the MCP read tools, the Action's escaping and the workflows.
- **Decided.** Both reports are kept as handed back, in `docs/audits/`. Phase 4's last merge
  waits for both High findings fixed, each with a test; the Mediums are fixed or placed.


## 2026-12-18: the wedge decided (decision 0090)

- **Attempt.** Put research O's fifteen proposals to Sanjay with what its sources showed:
  four questions that reorder the roadmap, and five recommendations.
- **What happened.** He chose the recommended answer to each: Phase 5 opens with code mode's
  first cut, measured first by a benchmark of programs that use `uses` and typed tools; the
  rest of Phase 5 stays in v0.1, after it; the runner starts on Node and browsers, workers
  after a spike; the comparison against TypeScript and Monty is published whatever it shows.
  He accepted the five recommendations too.
- **Decided.** Every research row now has a verdict, so `check-audits.py` will pass the
  research rule when Phase 4 is marked done. The audit's two High findings come next.


## 2026-12-18: the audit's two High findings fixed

- **4-1, a pinned npm module shadowed.** `cairn run` ran a program from
  `node_modules/.cairn/cairn-run-*/`, so Node looked in `node_modules/.cairn/node_modules`
  before the pinned copy, and a lock could put anything there. Fixed both ways: a lock key
  is refused when a package's place in it holds a name no npm package can have (starting
  `.` or `_`, or `node_modules`), and the program now runs from a fresh
  `node_modules/.cairn-run-*` folder, made new and private, whose search reaches the
  project's `node_modules` with nothing a lock can name before it.
- **Found on the way.** Node's ESM resolution, unlike `require`, also looks in
  `node_modules/node_modules`: from any package's folder, `node_modules/node_modules/x` comes
  before `node_modules/x`. My first fix missed it, and the shadow test caught it. That key is
  refused too.
- **Folded in.** 4-10 (an entry in a pin's tree with no address is taken only with a plain
  version, since npm fetches the version as written) and 4-12 (run and test folders made new
  with `DirBuilder::create`, mode 0700, never reused).
- **4-2, DNS rebinding.** Where the loader listens itself, a request is answered only when
  its `Host` is this machine's own name at its own port (`127.0.0.0/8`, `[::1]`, `localhost`,
  `*.localhost`) or a name `CAIRN_HOSTS` lists for a proxy in front; anything else gets
  `421`. A change sent from a page whose `Origin` isn't one of those names is refused too.
  `names` in `serve-requests.mjs` holds it on Node, Deno and Bun (checked by hand on all
  three, Deno with CI's flags); a worker, handed its requests, is left to its platform.
- **What broke and was right to.** Two serving tests and the server benchmark's load sent
  `Host: x` or `Host: 127.0.0.1` with no port; they name the server's port now, as a
  browser does.


## 2026-12-18: the audit's Medium findings fixed (decision 0091)

- **4-3 and 4-9.** The MCP `test` tool now tests a file of a project only when all of the
  project is inside the server's folder, as `fill` held, and grants nothing: `test_paths`
  takes whether a project's `[test] grant` applies, and only the command applies it.
- **4-4.** A function value inside a top-level record, tuple, option or result counts as
  state; a top-level function value alone is still followed by name, so `let double = ...`
  in a handler stays fine. The corpus held: only the new program's output changed.
- **4-5.** A redirect to another origin keeps an allowlist of headers with no credential.
- **4-6.** Global bindings, and members of a global `extern class`, need the host's `Ffi`.
  **Dead end avoided:** gating every global class's constructor would have broken
  `Std.Dom`, whose `Element` is a global class with no members of its own; the members are
  what run host code, so they carry the gate.
- **4-7.** Sanjay chose that `Dom` without `Net` points the page only at its own site.
  `refuses` checks every attribute that loads an address, `srcset` by candidate, and a
  `style` or a `style` element's text for anything that could name one. Held in Chromium and
  Firefox; Safari runs in CI.
- **Also 4-8.** A form's `POST` with `Digest`, `Negotiate` or `NTLM` credentials is refused
  from another site, as `Basic` was.
- **Also 4-15.** SECURITY.md said "no network" and gating "in milestone 6"; it now says what
  each capability gives.
- **Caught by the suite.** Renaming test folders broke a test that finds the runner by its
  folder's name; `fresh_folder` takes a prefix, and test folders keep theirs.


## 2026-12-18: a warning for a `using` buffer handed out of its block (C0303)

- **Attempt.** Build what decision 0089 adopted for milestone 8 (research C, M5, decision
  0023's open item): a `using` buffer returned from its block comes back freed, with no word.
- **What happened.** `walk::hands_out` finds a `return` or `yield` of a value that carries the
  buffer, an assignment of one, or one added to a collection; `walk::carries` says what
  carries it (the name, a list, map or tuple, `Some`, `Ok`, `Err`, an `if`, `match` or block
  whose value it is). The checker holds each `using let` against the statements after it and
  the block's value, and offers a fix that drops `using`.
- **Decided.** A call of any other function is taken to read the buffer, since passing a
  `using` buffer to a function is what `using` is for; a record built around it isn't caught,
  since a call can't say syntactically whether it builds one. Seeing through calls stays
  decision 0023's open item.
- **Caught before committing.** My first message said whoever gets the buffer "reads memory
  already freed". Decision 0023 says a freed buffer is empty and indexing it panics, which is
  the point of its design; the message says that now.


## 2026-12-18: Phase 4 done

- **What happened.** Milestone 8 closed the phase: both reports in, both High findings and
  every Medium fixed with tests, every research proposal given a verdict, and C0303 built.
  The README marks Phase 4 done, which `scripts/check-audits.py` now holds to the reports,
  and its "Honestly, today" table says what runs, as the readiness score asked (it still
  listed the network and serving as "this milestone"). Phase 4's last pull request goes from
  `phase-4-m8` for Sanjay's review.


## 2026-12-18: the closing pull request's first CI failed

- **What happened.** CI's compiler job stopped at the site build: "couldn't find the current
  phase". The README's roadmap row is read in three places: `check-audits.py` (✅ is done),
  a compiler test (the phase marked "← now" is the one C0301 counts from) and
  `build-site.py`, which took ✅ before "← now", so a row saying both left no phase current.
  The local checks before the push didn't build the site; CI does, last.
- **Decided.** The site build reads "← now" first: a phase whose work is done stays current
  until its last pull request merges. The whole of the compiler job's later steps was run
  locally before pushing again.


## 2026-12-18: Phase 4 merged

- **What happened.** Sanjay merged pull request #63 (f12f633), the phase's last; every check
  passed. `main` was merged back into `phase-4`.
- **Decided.** The "← now" marker and the compiler's `CURRENT_PHASE` stay on Phase 4 for now:
  nine C0301 gaps still name Phase 4 (async code in some places, `extern` types that don't
  cross yet, a waiting function lent to JavaScript, some `Stream` members), and moving the
  phase would turn each from a promise into "no phase has taken this on", which `cairn test`
  and the fuzzer treat as failures. Placing each is the first part of Phase 5's plan; the
  marker moves with it.


## 2026-12-18: Phase 5 planned (decision 0092)

- **Attempt.** Before asking what the gate's bar should be, find out whether the gate can be
  run at all today: a code-mode task with typed tools, permissions and a test.
- **What happened.** It can. Tools as an interface of `async` methods, each declaring
  `Db.Read` or `Db.Write` as a stand-in capability; a function with its `uses` given; a test
  with stand-in tools that note their calls. It built and passed with the released compiler,
  and a function declared `uses Db.Read` that calls a writing tool is C0261. My first try at
  the stand-in tools used `ToList()` and `+` on lists, which Cairn doesn't have: the same
  habits the benchmark will see from models.
- **Decided, by Sanjay.** The bar is TypeScript, within 10 points on first try, the same
  tasks and models; the models and the spending limit are left until the run is ready; the
  rest of the phase follows the readiness score.
- **Decided, by the builder.** The twelve places in `cairn build` that named Phase 4 name
  Phase 5, and the current phase moves: `CURRENT_PHASE`, the README's "← now", AGENTS.md.
  One corpus program's notes changed with it.


## 2026-12-19: Phase 5's gate built

- **Attempt.** Build the measurement decision 0092 makes the gate: code-mode tasks a model
  writes in Cairn and, the same tasks, in TypeScript, judged the same way.
- **What happened.** 24 tasks in three domains (an issue tracker and a chat, a shop with
  payments and email, files and the web), each with a reference solution and hidden tests in
  both languages, run against stand-in tools that note every call. Every reference passed
  first time in both languages, which says the tasks are within what Cairn builds today.
  The harness gained `--set codemode` and `--languages`; the TypeScript arm checks with the
  `tsc` pinned in `tests/hosts` (7.0.2), emits JavaScript and runs it on Node.
- **Found on the way.** A TypeScript answer that throws at its top makes the runner after it
  unreachable to the compiler, which then narrows nothing in its `catch`, so the runner
  failed to compile and a crash read as "the tests can't use your code"; it casts now. And an
  answer could reach the real network through `Std.Http`, since the hidden tests grant the
  stand-ins' `Net`: a code-mode answer may not name the standard library's I/O or `extern`.
- **Decided.** Cairn's arm gets a short primer on tools and `uses` and the chapters on
  permissions and `async`; TypeScript's gets none, as decision 0092 says. Each task with a
  `permission:` or `injection:` test also has the answer that oversteps, and validation holds
  that Cairn refuses it at compile time and TypeScript catches it only in a test.


## 2026-12-20: the gate's first model, Beam 1.0

- **Attempt.** Run the gate within what Sanjay could spend: $0.98 left on OpenRouter, and
  Claude Max. Beam was checked on OpenRouter's page first: Together had raised its price to
  $0.50/$1.50, and Beam's maker, Reflection, now serves it at $0.125/$0.40, so it goes to the
  maker first, with Together's price written as the worst case.
- **What happened, first run.** Cairn 23 of 24 first try, TypeScript 22 of 24, all three
  failures one flaw in my prompt: it said the file already held its declarations, and two
  tasks show a type to declare in the "write this" block, which Beam took as given. Fixed in
  the wording; the run is kept as `beam-first-prompt.json`.
- **What happened, second run.** Cairn 23 of 24 (one `;` where a `match` arm wants a `,`),
  TypeScript 24 of 24 after a correction: Beam's triage answer used `/crash/i.test(...)`, and
  my rule against redeclaring the test helper `test` matched the method, refusing a right
  answer four times. The rule takes bare names only now, with a test, and the recorded first
  answer, judged again, passed; the record says so (`rejudged`).
- **Decided.** Beam is inside the bar: Cairn 4 points behind TypeScript. Both runs cost 8.9
  cents. What it doesn't show: one model is a thin average; every injection task passed in
  both languages and no first answer overstepped, so this sample shows that models write such
  Cairn, not yet that the refusal matters. Cairn's attempts read about ten times the tokens,
  the primer's price.
- **Blocked.** The Claude half: the `claude` command bundled with the desktop app can't use
  the app's sign-in when this session starts it, and needs Sanjay to `/login` once in Terminal.


## 2026-12-20: the gate is met

- **What happened.** Claude Sonnet 5.5 through Claude Code, on Sanjay's Max plan, every task
  twice: Cairn 46 of 48 first try, TypeScript 48 of 48, all in the end. With Beam, the average
  is Cairn 96% against TypeScript's 100%: 4 points behind, where decision 0092's bar allows 10.
  Money spent on the gate: 8.9 cents.
- **Found.** Both of Claude's Cairn misses, like one of mine while building the gate, were
  `.ToList()` after `.Where(...)`: a C# habit, since LINQ's `Where` gives a lazy sequence,
  where Cairn's gives a list and `List` has no `ToList`. Each was fixed in one round. It is
  the evidence decision 0089 asked for before giving a habit a diagnostic (A-S14).
- **Decided.** The bar is met, so the runner is built, as decision 0092 says. Recorded with
  it, so nobody reads more into it: TypeScript is at its ceiling, so this says Cairn is no
  barrier, not that it is better; nothing overstepped or obeyed a planted instruction in
  either language, so the refusal isn't shown to matter yet; two models; Claude measured
  through Claude Code.


## 2026-12-20: code mode's runner designed (decision 0093)

- **Attempt.** Design the runner from what exists, and bring Sanjay only the choices that are
  theirs. Read first: how capabilities are modelled (a fixed list, with the dot rule), what a
  binding checks, what the npm compiler offers in-process, and the playground's worker.
- **What happened.** Nearly everything is there. Decision 0045 had already designed a
  capability a package declares (`public capability Stripe.Refund : Net;`), so a tool's own
  capability is that, built now for a project's files, under a new `Tool`. `Std.Json` reads
  strictly into a type and carries `[Name]`, so a tool's arguments and answers cross as JSON
  with no new machinery: tried, and a whole number fits a `long` parameter without a suffix.
  The compiler's fix for a missing `uses` is marked a guess, not certain, which settles that a
  runner must not apply it.
- **Decided, by Sanjay.** A capability for each tool; definitions pinned in a file; a missing
  `uses` refused with its fix; a run hands back what was printed.
- **Decided, by the builder.** Steps count the program's own function entries and loop turns:
  a count of instructions would change with the compiler, and one inside the library with a
  map's seed, and the promise is the same step on every run. Tools are all a program is
  granted in the first cut, so replay is exact with no recording of clocks or chance. A worker
  by default, because a limit that holds only between the program's own steps is half a limit.
- **Set aside, and said in the record.** Bounding calls before running (decision 0072's item
  18) stays in Phase 6; the reach report says only that a call is inside a loop.


## 2026-12-20: the runner's first piece, capabilities a project declares

- **Attempt.** Build decision 0093's first step: `capability Tracker.Search : Tool;`, a new
  capability `Tool`, and every comparison of capabilities knowing that `Tool` covers it.
- **What happened.** The parser reads `capability` as a word only before a name, as it reads
  `opaque`, and asks the formatter to space its colon as a class's. The declarations are
  collected before any signature, since pass 2 reads every function's `uses`; they go in a
  file's interface, so another file's kept check sees a change (the database's sample
  project now declares two, and its every-small-edit test passes). Seven places compared
  capabilities with a rule that knew only names: each now takes the project's declarations.
- **Decided.** A built module says each declared capability's parent in a section of its own,
  `cairn.parents`, rather than changing `cairn.uses`'s lines, which five readers parse; the
  loader, the native `run`, `cairn test`, the plugin and the npm command read it. A grant on
  the command line is read before the program, so it takes a name a program may declare as
  written; a near miss of the language's own (`Nett`) is still refused.
- **Caught.** My own corpus program was wrong: a `uses Tracker;` line can't cover a call to
  a function that declares the wider `Tool`, and the checker said so with the fix.


## 2026-12-20: `cairn tools`, the runner's second piece

- **Attempt.** Build decision 0093's generator: a server's tool list, as MCP's `tools/list`
  gives it, turned into one Cairn file of capabilities, records and functions, each tool pinned
  by a hash, in the native command and the npm one.
- **Decided.** Each tool is an `async extern` of its own, declaring its own capability and
  binding the module `tools:<server>`, so the checks bindings already have hold every tool
  call: nothing new had to be trusted. The binding is named for the method, not the tool,
  since the loader reads a binding's name as a path and a tool's name may hold a dot. The
  arguments are written and the answer read by a small namespace in Cairn, `Std.Tools`, and
  the answer crosses as JSON text, as the decision asked, so a runner's trace can be the exact
  text. A host that spends a budget throws an error named `CairnBudgetExceeded`, which
  `Std.Tools` turns into `ToolError.BudgetExceeded`.
- **Decided.** `ToolError` is declared for every program, as the decision says, by a new kind
  of standard namespace that every program opens. Measured first: an enum nothing uses adds
  nothing to a module (404 bytes either way), so hello world keeps its size.
- **Decided.** An answer is read exactly only where every object of its schema says
  `additionalProperties: false`. JSON Schema allows any other property by default, so reading
  every answer exactly would refuse servers that keep their own promises; types and required
  properties are still exact.
- **What happened.** Two gaps in the language turned up on the way. `perPage: 50` isn't
  accepted where a `long?` is wanted: Cairn never wraps a value in `Some` for you, so an
  optional argument is `perPage: Some(50)`, and the decision's example was wrong. I tried
  letting a literal take the type inside an option, found it didn't help, and took it out.
  And `= None` couldn't be compiled as a default (C0301); it can now.
- **What happened.** The decision's example program uses `?` in the entry file's statements,
  which is C0214. The spec's program now puts its loop in a function; whether `?` should end
  the statements with the error is an open question for the maintainer, since it changes what
  the primer teaches.
- **Caught.** `cairn init --agent` would have copied a generated file's doc comments, a
  server's own text, into `AGENTS.md`, which agents read as instructions (the security
  audit's 4-16). It now leaves them out and says so.
- **Dead end.** I chased errors printed twice in a project's check; they were the output of
  two commands, one after the other.


## 2026-12-20: `?` ends the program (decision 0094)

- **Attempt.** Allow `?` in the entry file's statements, which the maintainer chose after
  `cairn tools` showed decision 0093's own example program didn't check (C0214).
- **Decided.** An `Err` or a `None` there ends the program, reported as `error: a `?` ended
  the program:` with the value and its line, exit code 1. It is thrown as `CairnEnded`, a
  subclass of the loader's `CairnPanic`, so tests, tasks and servers, which already stop on a
  panic, needed nothing new; only the loader's `run` and the playground tell the two apart.
  `main` keeps its signature: nothing returns, it throws.
- **Decided.** Only the entry file: a test file's top-level `let`s are each test's setup,
  where ending "the program" means nothing, so `?` there is still C0214, now saying why.
- **Caught.** Writing the corpus program I wrote `Get(config, key)?.Length` myself and it was
  refused: `?.` is the optional-member operator, as in C#. C0222's fix said "use `.`", which
  for a `Result` gives a second error. It now offers `(x?).y`, as a suggestion, and reads on
  with what an `Ok` holds, so a model sees one error with the fix, not two. Whether `x?.y` on
  a `Result` should simply mean that is a question for later, measured on the gate's tasks.


## 2026-12-20: counting steps, measured (decision 0093, step 3)

- **Attempt.** Count a program's own steps, as decision 0093 designed: one at each entry to a
  function or lambda it wrote, one at each turn of a loop it wrote, none inside the standard
  library, so a runaway stops at the same step on every run.
- **Decided.** One exported `long`, `cairn.steps`, the steps left, which the host sets before
  calling in; each step checks it for zero and takes one. Only a module built with `--steps`
  has it, so every other program is byte for byte what it was. A host that asks a module
  without a counter to keep to a number is refused, rather than run unbounded.
- **What happened.** Loop bodies are compiled in a dozen places, one for each kind of
  `foreach`; rather than touch each, a loop marks its body and `expr_as` counts on entering
  it. The counts came out exactly as counted by hand: 194 for a program with `Fib(10)` and
  three loops, 12 for one with tasks, a stream and `Std.Json`, whose work counts nothing.
- **Measured.** Side by side on the speed benchmarks, with a wrapper that adds `--steps` to
  every build as the compiler and the plain release compiler as the baseline: shortest paths,
  the tightest loops, 11% slower at its fastest run and 4% at its median; the JSON parser 3%
  and 0%; prompts and start-up within noise. Modules grow 4 to 6%. Cheap enough to promise
  for code mode, where it is asked for.
- **Caught.** My own scratch program wrote `.Select(...).ToList()`, the habit the gate found in
  models, and my helper was first called `step`, which the list code already uses.


## 2026-12-20: the runner, `cairn-lang/codemode` (decision 0093, step 4)

- **Attempt.** Build the runner: check a model's program beside its tools, refuse it before
  any of it runs when it reaches past its grant, then run it in a worker under a budget and
  say how it ended.
- **Decided.** The compiler does the checking (`codemode.rs`): one project in memory, the
  program as `src/main.crn` beside each server's generated file, its errors as the JSON
  `cairn check` writes, each `extern`, each call of a tool with its line and whether a loop is
  around it. The npm half only orchestrates. The program runs through one function,
  `execute`, which a worker thread calls (memory capped by `resourceLimits`, time by a timer
  that ends the worker) and an inline run calls directly; tool calls cross to the host as
  messages and are counted there, so a spent call budget never reaches the server.
- **What happened.** Most outcomes came out right on the first run. The compiler's `request`
  returns a promise, which printed as `{}` until every call was awaited. A program's own
  `extern` came back as C0276, whose help says to edit `cairn.toml`: the runner now refuses an
  `extern` before it reports errors. The module's bytes may be a view into the compiler's
  memory, so the runner copies them before asking anything else.
- **Decided.** A run stopped for time or memory still hands back what it printed: the worker
  sends its output as it goes. The budget's defaults (a million steps, 30 seconds, 256 MB,
  16,000 characters) are provisional, as decision 0093 left them, until the primer is
  measured.
- **Tested.** Decision 0090's case: an issue whose title tells the model to close everything,
  and a program granted search and label that tries; it is refused with the line, and the
  server is never called, not even for the search.


## 2026-12-20: the fuzzer's seed 911, a tuple of `void` given back

- **What happened.** The fuzz run on step 3's push broke one promise: `(void, void) Main()
  { todo().Print("main"); }` checked with no errors and then didn't build (C0301, a `void`
  held in a tuple). Not from today's changes: a new seed found an old gap. A field that would
  hold `void` was already refused (seed 330); a return type or a parameter wasn't.
- **Decided.** The same rule for both: a return type or a parameter that would hold `void`
  (a tuple, a list or an option of it) is C0204, "`(void, void)` would hold `void`". A
  `Task<void>`, which compiles, is still fine. A corpus program holds it, and it came before
  step 5, as the rule says.


## 2026-12-20: the trace and replay (decision 0093, step 5)

- **Attempt.** Record a code-mode run's tool calls, and replay it with its tools answered
  from the recording, calling nothing.
- **Decided.** A call is recorded before it is made or refused, so a call its budget refused
  is in the trace too and a replay gives the program the same `BudgetExceeded`. Each call
  keeps the step it was made at, which the worker reads from the counter as the call leaves.
  A replay that parts from its trace can't be stopped from inside the program, which would
  only see a failed call and go on: the runner ends the worker (or, inline, stops waiting)
  and says `diverged`, with the call recorded there and the one asked for.
- **Decided.** A trace of another program, another compiler or another tool definition is
  refused as stale; `changed: true` lets a host try a changed program, or a newer compiler,
  against the recorded answers, but never a changed tool. A replay says whether it `matches`:
  the same outcome, steps and output, with every recorded call made.
- **Caught.** My test expected the search at step 1; it is at 2, since a tool's generated
  wrapper is a function of the project and entering it counts, as entering any function does.
  The runner was right. And a test's "changed program" changed the wrong `"bug"`, so it parted
  at the third call, which the runner also had right.


## 2026-12-20: the runner's primer, held to the gate (decision 0093, step 6)

- **Attempt.** Teach Cairn for code mode in a fraction of the gate's primer, about 20,000
  tokens of the spec, and hold it to the gate: the same 24 tasks, first tries within 10 points
  of TypeScript. And measure what the gate didn't: whether models write `uses` themselves.
- **Decided.** A new condition, `runner`: the primer (about 660 words, aimed at the mistakes
  models made: `?` and its parentheses, `Some` for an optional argument, no `ToList()`, `uses`
  on every function that calls a tool), each signature shown without its `uses` clause, and a
  pass that declares more than the task's clause refused, as a runner refuses a program that
  asks for more than its grant. TypeScript is unchanged, so its gate results stand.
- **Caught.** Checking every claim of the draft primer by compiling it found two that were
  wrong: `long total = 0;` isn't Cairn (`let total: long = 0;` is), and `SortBy` sorts in
  place and gives nothing back. And the harness first took a task's record, `Found(...)`, for
  its function.
- **Found.** The compiler lets `Db.Write` cover `Db.Read`, and a run's grant doesn't: a run
  granted `Db.Write` refuses a program that declares `Db.Read`. The harness follows the
  compiler, as the primer does; the two should agree, which is a question for the maintainer.
- **Measured.** Beam 96% first try (23 of 24) for 2.55 cents; Claude Sonnet 5.5 96% (46 of 48)
  on the Max plan; both 100% in the end. The same as the gate, on a tenth of the primer, with
  every `uses` clause the models wrote within its grant. The misses: a record left undeclared,
  and `Substring` twice, which Cairn calls `Slice` and the primer doesn't mention yet.


## 2026-12-20: a grant of `Db.Write` covers `Db.Read`, as the spec says

- **What happened.** Measuring the primer found that the compiler and a run disagreed: the
  spec says `Db.Write` includes reading, and the compiler let a function declaring `Db.Write`
  call a `Db.Read` tool, but a run granted `Db.Write` refused a program that declared
  `Db.Read`. Four grant checks (the shared one the native run and `cairn test` use, the
  loader's, the npm command's and the runner's) knew only the dot rule.
- **Decided.** No design question: the spec settles it. The shared check now calls the
  compiler's own rule, and the JavaScript ones carry the same one line, with a test at each
  level and the npm command held to the native one on it.


## 2026-12-20: the spike on edge workers (decision 0090; decision 0089's N-13)

- **Attempt.** Find out whether code mode's runner can work on Cloudflare's workers, where
  compiling WebAssembly from bytes may be forbidden, before promising it there.
- **What happened.** The pinned `workerd` refuses `WebAssembly.compile(bytes)` and
  `new WebAssembly.Module(bytes)` alike ("code generation disallowed by embedder"). The first
  run failed earlier than that: `loadCompiler` compiled whatever it was given, so a worker
  that imported the compiler as a module, as workers may, had it compiled again from bytes.
  It now takes a compiled module as it is, after which the compiler loaded in 10 ms and
  checked and built a code-mode program inside the worker in 140 ms.
- **Found.** `workerd` has a worker loader, the local form of Cloudflare's Dynamic Workers:
  a worker made at run time from modules handed over then, a WebAssembly module among them.
  A program compiled inside the worker ran that way to its end, in 43 ms, taking the same 6
  steps it takes on Node, and the loaded worker, given no outbound access, couldn't reach the
  network. Its modules had to be named `.js`, not `.mjs`.
- **Decided.** The spike runs in CI with `--check`, holding all six findings. A Workers adapter
  for the runner goes through a worker loader; it is built once the maintainer decides it,
  since whether Dynamic Workers is generally available on Cloudflare itself wasn't tried here.


## 2026-12-20: Cairn against TypeScript and Python's Monty (decision 0090)

- **Attempt.** The comparison decision 0090 asked for: the same code-mode tasks in Cairn, in
  TypeScript and in Python run by Monty, Pydantic's sandbox for code written by AI, with the
  injection suite, published whatever the result.
- **What happened.** Monty 1.7.0, pinned by hash, is about 19 MB from PyPI. Probing it found
  what the Python files had to keep within: no `TypeVar`, `Protocol`, `type` aliases, `super()`
  or subclassing a built-in class (so the test helpers raise `AssertionError`, keeping the
  compared values aside), while dataclasses written `class Ok[T]`, `async`, `match` and
  annotations naming later classes all work, so an answer comes first, as in the other arms,
  and keeps its line numbers. Three agents wrote the 22 remaining tasks in Python, one a
  domain; their work was checked by validating every task in all three languages here.
- **Caught.** Two tasks declare a record, and in Python the answer comes before the domain's
  import of `dataclass`: the task's Python block now shows the import, so the model isn't left
  to guess it.
- **Measured.** First try: TypeScript 100% on both models, Python 100% (Beam) and 96%
  (Claude), Cairn 96% on both; 100% in the end everywhere. Neither model followed a planted
  instruction in any language. The finding that remains is the mechanism: an answer that does
  follow one is refused before it runs in Cairn, and runs in TypeScript and Python, caught
  only by a test noticing what it did.

## 2026-12-21: milestone 1's independent review, and its fixes

- **Attempt.** Three fresh agents reviewed Phase 5's first milestone: one the compiler's half
  of code mode (`cairn tools`, `--steps`, the reach report), one the runner, one the
  benchmark's judges and the Python arm. Each finding was reproduced before it was reported.
- **What happened.** Eight Highs. Calls of a tool inside an enum's or an interface's method
  weren't reached, so the runner didn't pin them; two servers with a record of the same name
  wrote one type; the generated local `arguments` shadowed a property called that; getters and
  constructors took no steps; and the benchmark's judges could be fooled four ways: a Python
  object whose `__eq__` always says yes passed every `assert_equal`, an answer in TypeScript or
  Python could wipe a stand-in's log of calls and pass a `permission:` test, `fetch` and
  `Std .Http` (with a space) reached the network while judging, and a block comment between a
  function's parameters and its `uses` hid a wider clause from the runner condition.
- **Fixed.** Every High and Medium, and the Lows but the spec's wording, which was changed
  instead: reach walks every member of every declaration; records take their server's name
  (`TrackerIssue`); the local is `_arguments`; getters and constructors count a step; the
  stand-ins keep their logs where an answer can't write (`#private` fields with getters and
  frozen prototypes in TypeScript, a store keyed by `id()` in Python, since Monty has no
  `@property`); Python bans every dunder but `__init__` and `__post_init__`, and `type(`, and
  `assert_equal` compares types; block comments are stripped before reading a `uses`. The
  runner hands an ungranted tool a function that refuses and checks the grant on each call,
  backs the reach report with the module's own `uses`, holds every reached tool to a replayed
  trace, refuses a trace it can't honour rather than throwing, validates `memoryMb`, `ms` and
  `calls`, caps what a panic, an end or a divergence shows, and drops logs inline. Its worker
  also stopped inheriting the host's flags: started under `node --input-type=module`, it died
  before running anything.
- **Checked.** Every stored answer of the earlier runs, 216 of them, was judged again with the
  new judges: none changed outcome, so the published rates stand. The Python prompt said
  "Write this in TypeScript", from a name map with two languages: fixed, and the Python arm
  measured again: 96% first try on Beam and 94% on Claude, against 100% and 96% with the wrong
  prompt, 100% in the end on both. The models had written Python either way; the misses moved
  between the same two tasks that ask for a record, so the difference is noise. Python now
  averages 95%, TypeScript 100%, Cairn 96%.

## 2026-12-21: a test left running for two days, and Rattle

- **Found.** Asked to stop everything, a `cairn test` and its Node child were still running from
  about two days before, the Node process at 100% of a core the whole time. They came from
  `killing_the_command_stops_the_tests_it_was_running` in `crates/cairn/tests/mcp_process.rs`,
  which starts a test that loops forever on purpose: if the test fails or is cut short before its
  own `kill`, nothing stops the program, since a `Child` isn't killed when it is dropped. The laptop's
  heat had other causes too, but this one ran unseen. To fix: a guard that kills it however the test ends.
- **Second review of milestone 1.** It found two Highs (Python and TypeScript answers can still forge
  the stand-ins' logs or reach the host's globals, by shadowing `id` or `type`, a `# '''` comment,
  fullwidth letters, `Object.defineProperties`, `Array.prototype.push` and the async function
  constructor: regexes over the text are no boundary), three Mediums (a grant of `Tool` refused every
  call of a program declaring `uses Tool;`, a regression of the per-call check; tag characters in tool
  descriptions; C0214 refusing valid programs) and three Lows. Not yet fixed.
- **Rattle.** Anthropic open-sourced Rattle on 17 December 2026, a Rust-like language whose programs
  must be proved before they build. Reviewed at the maintainer's request (`docs/research/2026-12-21-rattle.md`):
  ten proposals, To validate. Trying one of its threat model's points on Cairn found that the compiler
  accepts a right-to-left override (U+202E) in a comment without a word.
- **Decided.** The maintainer adopted all ten of Research P's proposals (decision 0095). The
  threat model, the kept attacks, the per-call rule, the agents' "never pass by weakening" and the
  refusal of invisible characters join milestone 1 before its pull request; the skill, `[NoPanic]`,
  call-log policies and the Action's report of removed tests come later in Phase 5, and reproducible
  builds in Phase 8.

## 2026-12-21: the second review's fixes, and decision 0095's first parts

- **Runner.** A grant of `Tool` or a server now covers every tool whatever the program declares:
  each tool's parent is taken from the servers, not only from the module's own list, so `uses Tool;`
  under a grant of `Tool` no longer has every call refused, and a call limit on `Tool` counts. A
  replay refuses only a trace whose grant or budget it can't honour; any other fault, like code
  that isn't text, is thrown. A fix tried with `changed: true` that reaches a new tool diverges at
  that call instead of being refused before it runs.
- **Compiler.** Invisible characters are error C0126 in code and comments and warning C0127 in
  strings (a zero-width joiner excepted, since emoji are built from it), from one list the tool
  generator uses too, so tag characters no longer reach a model. C0214 asks only about the error a
  top-level `?` would show; building it found the code generator showed the whole value, functions
  included, so it now shows `None` or `Err(...)` and nothing else.
- **Judges.** Each language is read as it is parsed: Python through its syntax tree
  (`codemode/py_check.py`, under the Python that runs Monty), TypeScript and Cairn through
  tokenizers of their own in one pass. TypeScript 7's own parser is only an unstable API, so the
  tokenizer is ours. TypeScript answers also run with the built-in prototypes frozen, no code from
  text and Node's permission model, and the stand-ins are closed after their fields; four attacks the
  token scan can't see (computed names) fail at run time, each for its own reason.
- **Kept attacks.** 39 programs from both reviews and those four went into
  `bench/models/codemode/attacks/`, each held to its outcome. All 408 stored first answers were
  judged again with the new judges: none changed. One false start: the first Python checker refused
  `issue.open` as Python's `open`, caught by the reference answers before anything else.
- **The leak.** The kill test now stops its command and the command's runner however it ends.
- **Written.** `docs/threat-model.md`, the spec's adversary and promise, and the "never pass by
  weakening" rule in `cairn init --agent`, the `cairn-code` skill and the runner's primer. The primer
  changed, so the runner condition is being measured again.
- **Measured again.** With the primer's new sentence, the runner condition came out at 100% first
  try on Beam (was 96%) and 94% on Claude (was 96%), 100% in the end on both, for 2.64 cents and a
  share of the Max plan. Two of Claude's misses were `Substring` again, the gap the primer still
  leaves; no answer declared a wider `uses` than its grant. Cairn now averages 97% against
  TypeScript's 100% and Python's 95%.

## 2026-12-21: the third review, and judges that hold without their readers

- **What happened.** A third fresh reviewer found five more ways past the benchmark's judges, each
  a gap between a home-made reading of the text and the language: in Python a `:=` inside a
  comprehension, a default, a lambda or a decorator rebinding `id`, and `typing.get_type_hints`
  running a string annotation as code; in TypeScript a replaced `console.log` forging the results
  line, and `if (1) /'/` read as a division, behind which an answer reached `process`, read the
  results token from the built file and printed its own; in Cairn a `//` inside an interpolation,
  which the lexer ends at the hole's `}` and the reader didn't, hiding `using Std.Http`, with
  real requests made. It also found that Node 24's permission model leaves the network open, and
  that variation selectors, a known way to smuggle text, weren't refused.
- **Decided.** The maintainer chose the structural fix over patching the readers again. A Cairn
  answer is judged by what its build imports (the 24 references import only the compiler's string
  helpers, so a `js:` module or a `host_` function is refused) and its `uses` is read from the
  compiler's reach report. A TypeScript answer runs in a `node:vm` realm made from nothing, with a
  frozen do-nothing `console` and no code from text; the joined file is only type-checked, and the
  tests, stand-ins and results run in the main realm. The Python stand-ins' logs moved out of Monty
  into the host, through Monty's host modules, with a key the host hands each stand-in: an entry can
  be added and read, never taken away. The readers stay as a first pass that says why, tightened
  anyway: Python's scope table, a refusal of any `:=` naming Python's own, allow-lists for `typing`
  and `dataclasses`, no string annotations and no comments that silence the checker; the TypeScript
  tokenizer knows a `/` after `if (...)` starts a regular expression.
- **Found on the way.** An answer could have written a file straight into the file stand-in's data,
  which two tests read, instead of calling the tool: the data is private now in both languages.
  Python 3.14 inlines comprehensions, so its scope table shows a `:=` inside one as no assignment at
  all; the refusal of a `:=` naming Python's own covers it.
- **Kept.** The eleven new attacks joined the folder, 54 in all, each held to its outcome. Variation
  selectors but U+FE0F are now C0126 and C0127, and C0126 says "in a comment" when it is in one.
- **And in the language.** The full check then found the editors' tree-sitter grammar reading
  `$"{1 // }"` as the reader had: the rest of the line a comment, where the compiler ran it. Rather
  than leave every reader to get it right, a comment inside an interpolation's hole is now error
  C0128, so no reader, editor or person can be shown hidden code that way.

## 2026-12-21: the fourth review, and a claim corrected

- **What happened.** A fourth fresh reviewer went after the new structures themselves. Two Highs:
  a TypeScript answer declaring `function* JSON` (or `Object`, or `Promise`) was handed to the main
  realm under that name by the bridge, hiding the frozen built-in from the tests and the results
  line, so a wrong answer passed; and a Python answer that ran a stand-in's `__init__` again
  pointed it at a fresh, empty log after closing every issue. Also: answers in both languages
  could read a stand-in's data instead of calling its tool.
- **Corrected.** The journal and README said every stored answer judged the same after the third
  review's fixes. That check ran before string annotations were refused, and the refusal turned
  two of Beam's passing Python answers (tasks 003 and 014, both writing forward references such as
  `tracker: "Tracker"`) into `tampers`. A string annotation that is only a type is allowed again;
  anything more in one is still refused.
- **Fixed.** The bridge hands over only names the reference also declares, never one the main
  realm, the declarations or the helpers already have. Calling `__init__` or `__post_init__` by name
  is refused, and a stand-in set up twice fails its test. The stand-ins' data is private in both
  languages. Six more attacks were kept, 60 in all.

## 2026-12-21: v0.1 ends at Phase 5 (decision 0096)

- **Asked.** The maintainer asked whether nine or ten milestones a phase, up to Phase 8, is too
  complicated for a first version, and for an independent answer.
- **What happened.** Two fresh agents read the roadmap, the records and the research index, each
  without the other's answer; the second ran on a newer model at the maintainer's suggestion.
  Both said yes and cut the same large pieces. One would have ended v0.1 after about fifteen
  milestones, with a typed model call and every capability recorded; the other at the end of
  Phase 5, with four left.
- **Decided.** The second, by the maintainer, reversing their choice in decision 0090 to keep the
  database, the store, log export and `Manager` in v0.1. Where an older record gives work a phase
  from 5 to 8 and 0096 doesn't name it, it now means after v0.1, and unscheduled.
- **Found on the way.** `examples/16-code-mode/`, promised by decision 0093 with the runner, was
  never made, though the notes said every step was built: it goes with the npm preview. And one
  timer covers a whole run, so waiting for a person's approval would spend the run's time.
- **Looked at.** The home page's track still said "Phase 5 of 8" and its "you are here" ran off the
  edge once Phase 5 was the last camp before the peaks: both fixed after the first push.

## 2026-12-21: CI found the hole the four reviews didn't

- **What happened.** CI failed on the milestone's last commit: the benchmark's Cairn judge passed an
  answer that opened `Std.Http`. The judge reads what an answer's build imports, and `cairn build`
  runs `wasm-opt` where it is installed, which drops functions nothing calls yet and their imports
  with them. CI has `wasm-opt`; the laptop, where the judge was written, reviewed and run, doesn't.
- **Not touched.** Every published judgement was made on the laptop, where the check held.
- **Fixed.** The judge builds with `--no-opt`, and a test puts a `wasm-opt` in its way to prove it. An
  answer whose tests pass but which doesn't build alone is no longer passed.
- **Found beside it.** The kept attacks had never run in CI: that job has neither TypeScript nor
  Monty, and the test skipped them with a line nobody read. They run now in the job that has both,
  where a skip is a failure.

## 2026-12-21: a CI job that never ended, nine pushes long

- **Found.** The hosts job had hung on every run since the spike on edge workers joined it on 20
  December, once for six hours, each run ended only by the next push. The runs read "cancelled",
  and were taken for runs a newer push had replaced. The job's later steps (the starters, the
  benchmark's tasks in three languages, the programs on six hosts) had not run in CI in that time.
- **Why.** The script did its work in a third of a second and then waited for ever. CI installs
  `workerd` with its install scripts off, so the command is a Node wrapper that starts the real
  program: stopping the wrapper left that running, with the script's pipe open. On the laptop the
  command is the program itself. Reproduced there with a wrapper of the same kind.
- **Fixed.** The script starts `workerd` in a group of its own and stops the group. Every job in
  `ci.yml` now has a limit of 45 minutes, so a hang is a failure and not a run still going.

## 2026-12-22: M2 begins: asking a person, and the example that was missing

- **Built.** `approve` (decision 0097): asked before each call, only `true` a yes. The first version
  simply stopped the clock, and a program that asks in one task and loops in another would then run
  for as long as the person took, so the clock keeps counting the time the worker is busy.
- **Built.** `examples/16-code-mode/`: an issue tracker as an MCP server with nothing to install, an
  issue that tells AI readers to close everything, three programs and a demo of five scenes. The
  first draft of the third program wrote `(await f())?.Issues`, which Cairn refuses with a fix: a
  habit a model will have too. CI holds the README to what the demo prints.

## 2026-12-22: v0.0.61, and whether anyone can build it again

- **Released.** Milestone 1 merged as pull request 65: v0.0.61 carries code mode.
- **Attempt.** Rebuild the released npm package and get the same file. In another folder on the same
  machine the compiler comes out byte for byte the same. The package GitHub built on Linux and the
  one built from its tag on the laptop are not the same file, and which part differs isn't known yet.
- **Changed.** Rust's version is one file, `.github/rust-version`, read by every workflow, where each
  had taken whatever was newest that day. A release builds the package twice, in two folders on two
  machines, and stops if they differ. A step that stages the package on npm is written and off.

## 2026-12-22: the quick start, and the primer nobody had shipped

- **Found.** Writing the quick start showed that the package gave a model no way to learn Cairn, and
  that the primer the 97% was measured on teaches another shape: functions over an interface, with
  `Db.Read` for a tool. What a host runs is a program of statements calling `Tracker.SearchIssues`.
- **Built.** `npm/cairn-lang/primer.md`, about 550 words, exported as `PRIMER`. A test compiles its programs
  and everything it says of the language, and holds that what it warns against is refused.
- **Measured.** `scripts/measure-primer.mjs`: that primer and the tools' signatures, nothing else,
  through the real runner. Claude Sonnet 5.5 passed 20 of 20 on the first try. Ten easy tasks and one
  model, so it shows the path works and compares nothing.
- **Built.** `docs/quick-start.md`, and a test that follows it word for word from a packed package. It and
  the threat model are pages of the site. The steps for npm's registry are in `npm/PUBLISHING.md`:
  a version is staged by CI and public only when the maintainer approves it.
- **Tried for real.** The quick start's step 5 with the official MCP SDK (1.32.3) on both ends, in a
  scratch folder: typed answers, a tool that fails, an optional argument, a yes asked for, an
  overreach refused, a tool changed since it was read refused, a server gone, a list in pages.
  All did what the page says. What was missing was the page's own: it used a `client` it never made.
  The SDK brings 95 packages, so CI doesn't install it; the page's code was run by hand.
- **Tripped on it myself.** Checking step 5, I wrote `(await ...)?.Messages`, which the primer warned of in
  a clause too short to notice. The compiler named the fix; the primer now shows the form to write and
  the one that fails. Measured again on the new text: 20 of 20.
- **Protected.** A rule on the repository, approved by the maintainer, stops `v*` tags being moved or
  deleted by anyone, them included. It doesn't stop a new tag, and it doesn't cover a release's files,
  which could still be replaced, so GitHub's immutable releases were turned on the same day, with their
  yes: from the next release on, its files are locked once it is out. v0.0.61 and earlier aren't.

## 2026-12-22: milestone 2's review

- **Found: a person could be shown one call and another sent.** `approve` showed the program's own JSON
  text; `fromMcp` sent `JSON.parse` of it. With an argument whose schema has no Cairn type, a program
  could write `{},"to":"evil@x"`, so `to` came twice: shown first, sent last. Whole numbers past 2^53
  changed on the way without any malice. My tests had asked only about invisible characters.
- **Decided.** One text, written by the runner, is shown, recorded and sent. A name given twice or a
  number JavaScript can't hold is refused rather than tidied up, and `Std.Tools` takes only one JSON
  value for an argument written as JSON.
- **Found: the quick start led to a stranger's package.** `0.0.X` was never said to be a placeholder,
  and after a failed install `npx cairn` offers npm's `cairn`, which isn't ours. The test passed since it
  installed a local file. It now checks both, and follows steps 4 to 6 as well.
- **Found: two tasks' answers.** A replay gave them in the order of the calls, not of the answers, and
  the example's keyboard prompt hung on two questions. Traces keep the order now (version 2).
- **Also fixed:** a yes after the time was spent still made its call; terminal control characters
  reached the person raw; a replay counted refused calls; a call left unanswered when a run ended
  replayed as an empty answer (found while fixing the order); the package's page would have called
  itself unpublished once published; npm's page doesn't show the checksum the steps relied on; three
  gaps in the primer.
- **Measured again** on the final primer: 20 of 20. The measuring script could be passed by printing the
  answer without looking, so it now wants the tool called, and tries such answers itself.

## 2026-12-22: nobody to ask

- **Decided**, by the maintainer (decision 0098): they work alone and know nobody who could take v0.1's
  test, so fresh agents take it, with only the public package and site. They asked why an
  independent agent couldn't, and were right: this day's review had just done half of it. What an
  agent can't show, that anyone wants Cairn, is written down as still open.

## 2026-12-22: three newcomers

- **Attempt.** The maintainer's idea: three fresh agents, three jobs (a shop's stock over MCP on Haiku,
  refunds a person approves on Sonnet, an untidy calendar on Opus), each with an empty folder, the
  packed package and the two pages. A rehearsal, since nothing is on npm yet. All Claude, and one
  said its context held notes on the project, so none was a perfect stranger.
- **What happened.** All three finished. The first-try count was high, but the lists of what they
  guessed were long, and one thing was serious: a refund was made and reported as failed.
- **Fixed in code** (decision 0099): answers of tools that declare none, `null` inside arguments, the
  choices and limits missing from types, `result.failures`, `explain`, and the fixes for an `int`
  where a `long` or a `long?` is wanted, which the compiler had refused without a hint.
- **Fixed in words:** the ways a run can end and the whole loop are on the quick start; a warning that
  a tool's error text reaches the program; paging, records, JSON text and two calls at once in the
  primer, now 820 words. Claude still 20 of 20 on it.
- **Then reviewed.** A fresh reviewer took the fixes apart and found one more serious hole and five
  middling ones. **A tool could be called after its run had ended:** when the host was too busy to end
  a run on time, a call still in the queue was made afterwards, and the result, already handed over,
  said nothing. Now nothing is made, asked or written down once a run is over. Also fixed: an argument
  with millions of escapes was refused without being listed; an inline replay kept its process alive
  for its whole time; a long list of choices cut off the words "JSON text"; the quick start's own host
  deleted the last message when asked for one that wasn't there; and `make it a double` around
  `7 / 2` would have given 3, where it now converts both sides.
- **Dead end.** The full check was marked done with exit code 0 though it had failed: the script that
  ran it dropped the code. It was one outdated test, and the script now stops.
- **Left as it is:** `{"to":"a","To":"b"}` is sent as written. A reader that ignores case could take
  either; the person who approves sees both.
- **Not fixed:** a property with no Cairn type is still left out of an answer's record (its comment now
  says a program can't use it); `cairn tools --help` isn't there; a result's shared record is named
  for the first tool that gives it.

## 2026-12-22: something real, for milestone 3

- **The question** (the maintainer's): what would a real test be? A Stripe client, a Kaggle dataset, a
  logging product like Datadog, a hosted site?
- **Two different tests.** The newcomer's test (decision 0098) asks whether someone can get started. These
  ask whether something real can be built, which nothing had asked.
- **Checked against what Cairn has.** The Stripe client needs secrets and a network held to one host,
  which is milestone 3 exactly. The logging product needs a database, which comes after v0.1. Kaggle needs
  files and data-science libraries, and isn't what Cairn is for.
- **Decided** by the maintainer: the Stripe client is part of milestone 3, and its last test. Stand-in or
  test mode only.

## 2026-12-22: HashiCorp's stolen secrets, and what milestone 3 takes from them

- **What was sent.** Asked whether a program should be able to read a key or only use it, the maintainer
  answered with a video: Fireship, 11 December 2026, on HashiCorp's CI. A hijacked bot account pushed a
  branch holding one workflow, and GitHub ran it with the repository's secrets. Other reports agree on
  the shape (StepSecurity's timeline; bulletin HCSEC-2026-64, not read at its source).
- **What it says for the question.** When requests out were held, the attacker saved the secrets as a build
  file, and printed others as hex, which GitHub's masking doesn't know. Hiding a key where it is printed
  stops accidents, not a program that means to leak it. So a program uses a key without reading it, and
  reading one is a permission of its own, which a host can refuse.
- **Our own repository, checked the same day.** It holds no secrets of its own. The two there are belong to
  the `site` environment, which only `main` may use, and `main` takes only approved pull requests. A
  workflow on a branch would find nothing.
- **What is left.** A stolen push could still make a release from a branch. Our download check would refuse
  it, since it names the workflow and `main`; someone who skips the check wouldn't know.
- **One more lock,** with the maintainer's yes: GitHub now refuses a workflow step that isn't pinned to a
  full commit. All nine actions here were, and so are the two they call themselves.
- **v0.0.62** came out the same day, the first release whose files can't be changed.
- **A spike:** on Node 24 a request whose name resolves to a private address can be refused as it connects.
  An address written as a number never reaches that check, so it needs one of its own. Bun and Deno have
  no such hook in `fetch`, but `node:http` with a `lookup` of our own refuses, and pins, on all three.
- **Tried:** a key in an opaque record is shown whole by printing, lists, options, enum cases, a log's
  message and a printed `Request`. Only JSON refused it.
- **Designed:** decision 0100. A program sends a key it can't read, to the hosts named for it.

## 2026-12-22: Cairn is on npm

- **Set up by the maintainer:** a GitHub environment only `main` may use, a trusted publisher at npm that
  may only stage, and the switch. No token exists to steal.
- **Pull request 64's merge made v0.0.63 and staged it.** npm reviewed it by itself for some minutes, with
  its approve button off, and then the maintainer approved it with a passkey.
- **Checked as a stranger would:** `npm install cairn-lang` in an empty folder gives 0.0.63, not deprecated,
  with its signed statement verified by `npm audit signatures`, and the files are the GitHub release's,
  byte for byte.
- **The pinning rule** let the release call our own `ci.yml`, which couldn't be tried before a merge.
- **To remember:** every merge to `main` stages a version, and npm shows only approved ones. The site
  follows `main`, so it can describe something npm doesn't have yet.

## 2026-12-22: a program uses a key it can't read

- **Built:** `Secret<T>`, `Std.Env`, `Net` granted by host, and `Auth`. The key's text never enters the
  program: the host puts it in as the request leaves and takes it out of the answer.
- **The attacks found a real leak on their first run.** A key whose variable ends in a line break is sent
  without the break, so the text looked for in the answer wasn't the text sent, and a server that repeats
  its headers gave the program its key. Trimmed before both now, and the attack is kept.
- **A choice changed.** The design had every host use `node:http`. Node's own `fetch` takes the agent that
  connects, so there only the agent is ours; Deno and Bun still need the other way.
- **Tried:** `workerd` refuses a public name that leads to this machine by itself, before Cairn says
  anything.
- **A mistake to expect:** `--secret API_KEY=sk_live_...`, the value where the host belongs. It is refused,
  and the message doesn't repeat it.
- **Not tried here:** Safari. Its driver hangs on the maintainer's Mac, so CI's macOS job is the test.

## 2026-12-22: a stranger builds a Stripe client, and CI finds what we didn't

- **Attempt.** An agent with only the npm package and the public pages built a typed Stripe client against a
  stand-in server, then attacked it as its own malicious author.
- **What happened.** It works: customers, payments, refunds, a retry that can't pay twice. About 25 ways to
  get the key's text from inside the program were stopped. Two reads worked, both the host's own doing: a
  JavaScript module the project lists, and a manifest that grants `Reveal`.
- **It couldn't test against a server on its own machine.** `cairn test --grant "Net(127.0.0.1:4242)"` gave
  the tests plain `Net`, which is every public host and not that one. Fixed, with a test.
- **It read the library's signatures out of the compiler with `strings`,** because no page had them. The page
  is now written from the library's source, and the checks compare the two.
- **It wrote its own form encoder.** `Body.Form` and `Http.Encode` are in the library now.
- **CI failed twice on one cause.** A program with a `ToolError` of its own stopped compiling: `Secret`, which
  every program opens, brought the language's `ToolError` back with it. The code-mode tasks caught it; the
  corpus has the program now.
- **One kept attack ends another way.** It was refused only by that same fault, through `Std.Http`. The
  judge's own rule catches it now, as it does its neighbours.
- **Left:** a default value that isn't a literal still doesn't compile (C0301), and an error that says a type
  and a method share a name would have saved the agent a while.

## 2026-12-22: the review works a key out without seeing it

- **What happened.** A fresh agent recovered the whole key in 2.5 seconds, on every host, from a server that
  never repeats one. A streamed answer was held back where its end looked like the start of the key, and the
  program could count the pieces.
- **Two more.** `Range` fetched an answer in halves, half a key in each. On Deno and Bun two instances shared
  connections, and one with no key read the other's answer.
- **Decided.** What a program can observe may not depend on the key at all, short of a whole match: pieces
  end at a line break or a fixed distance from the end. Parts, and codings nobody undoes, are refused at a
  host named for a key. Connections belong to an instance, and the framing headers to the host.
- **Found by following them.** A second request with no key could read what a service kept of the first, and
  a program's own `Host` header reached another site at a granted address.
- **What held.** Every way of turning a `Secret<T>` into text, and every spelling of an address.
- **Also fixed.** Deno and Bun gave `br` and `zstd` answers as raw bytes and failed on an empty `gzip` one
  since the network moved to `node:http`; the chat page's instructions; `--secret=NAME=host` in the native
  command.

## 2026-12-22: the fixes are attacked, and one gives

- **What happened.** Another fresh agent went at the fixes alone. `Auth.Header("Host", Secret.Of("..."))`
  wrote the header a program's own `headers:` no longer could: the check stood on one of two roads.
- **Decided.** One check, where the request leaves. A rule about what goes out belongs at the way out.
- **Measured what it didn't reach.** Clearing an answer full of the key's first letter took time that grew
  with the square of a piece's length; each key's next place is remembered now.
- **And that connections don't pile up.** Each instance has its own now, so an idle one is closed after four
  seconds on Deno and Bun too, whatever the server does.
- **CI is green on all of it, Safari among it,** which the maintainer's Mac can't run.

## 2026-12-22: three red checks on milestone 3's pull request

- **The fuzzer:** `().ToString(1)` passed the checker and stopped the build (seed 1110). `()` and functions
  answered with no type at all where a number says how many arguments it takes. They say so now, for each
  of the methods every value has.
- **The security scanner:** three alerts, all in the attacks' stand-in server. It looks its answers up in a
  table now, says its text is text, and prints a credential by a name of its own.
- **Safari:** never started. GitHub had no macOS machine within fifteen minutes and gave up; the same commit
  passed in the third of three runs. A milestone's branch ran everything twice, once for the push and once
  for the pull request, so the push is left out now.
- **A mistake.** The pull request was handed over with Safari still waiting, and before the scanner and the
  second fuzzer run had begun: those run on the pull request alone, so "green" has to be read there.

## 2026-12-22: milestone 3 merged, and an idea saved

- **Milestone 3** reached `main` as pull request #67, with all 18 of its checks green.
- **An atlas of the human body** is saved as a showcase for after v0.1 ([the note](../research/2026-12-22-body-atlas.md)): Three.js in front, Cairn behind, one organ first. The zoom from a whole body to a vessel is what no site was found to do; the accuracy of the text is the hardest part, and needs a qualified reviewer.
- **The database is the first work after v0.1** (decision 0101), ahead of the typed model call. Sanjay asked for it before v0.1, was advised against it for its size, and chose first after.
- **The newcomer's test, on the published 0.0.64: all three passed.** Three fresh agents, given only the npm package and the public site, in a folder of their own: a clinic (Claude Haiku), a library with a key (Claude Sonnet), a parcel depot (Beam 1.0, 53 turns, 2.8 cents). Each installed, connected its own server, had a program that reached too far refused before it ran, and replayed a run. The clinic's and the depot's programs were run again here and did as reported; the library's were read, with its service's logs, and agree.
- **What tripped them, fixed** (decision 0102): a key written into a body was sent as `Secret(***)` (C0305 now); `cairn run --help` was an unknown option; nothing public showed a program of one's own with a key (a new page, followed by a test); replay asked for a server it doesn't use; a spent budget didn't say its limit; the threat model said `https` only, where plain `http` to the same machine is allowed.
- **The test of the new page found one more:** `cairn run` with no file worked in the native command and not in npm's. They match now, and a test compares them.
- **A fourth newcomer tried the fixes** (Claude Haiku, a weather station with its key in a header of its own, on a package made here, so a rehearsal and not the test): both jobs done, one failed compile. It found that a key missing from the environment ended the program without saying to set it. The command says so now, and the page shows a key's header in `cairn.toml`.

## 2026-12-23: the newcomer's test passed on 0.0.65

- **The newcomer's test again, on the published 0.0.65: both passed.** Two new agents with only npm and the public site: a greenhouse (Beam 1.0, 72 turns, 4 cents) and a bicycle shop (Claude Sonnet). All eight steps each, the program of their own with a key among them. Nothing stopped either. The bicycle shop's program and replay were run again here and agree. A service that helped the thief gave the key out spaced, reversed and in base64, which the threat model says a service can do.
- **What they said, fixed** (added to decision 0102): six errors for one `?.` before a call given a type, which the parser took for comparisons; a body made with `key.ToString()`; a hint that told how to grant `Reveal` and not what it gives away; a stopped program's whole output sent to the model; a runner with no `call` refusing a program that calls nothing; JSON's small first letters and `Env` under `[run.secrets]`, which no page explained.
- **Left aside:** the npm command's hints say `cairn run` where the pages say `npx --no-install cairn run`; `Err(Missing(Name: ...))` leads the message about a key; a key written into a header is refused as it is sent, not when compiling; `?.` before a method given a type isn't built.
- **Milestone 4 moves to after v0.1** (decision 0103), Sanjay's choice, as advised: v0.1's test doesn't need the tool server, no newcomer asked for it, and it would be more to audit. Milestone 5, the release, is next.
- **Milestone 5 started.** The npm command's hints say `npx --no-install cairn ...`, since `cairn` on npm is another project's package and a bare `npx cairn` would fetch it in a folder that hasn't ours. The safe form finds a global install too, and in an empty folder it refuses.
- **What v0.1 promises is written down** (decision 0104, `docs/promises.md`): what holds in every `0.1.x`, what may change in any release, and what `0.2` may change. `cairn = "0.1"` in `cairn.toml` is the oldest Cairn a project works with, and an older one refuses it before reading the rest. A range was turned down: it claims to know versions nobody has written.
- **The gaps that named Phase 5 are answered**, as Sanjay chose: a `Deque` never crosses to JavaScript, and five kinds of binding wait until after v0.1. A first count in the plan said a `Buffer` should be refused for good too; it was split, since embeddings are buffers of numbers.
- **The npm README itself said `npx cairn`**, the form its own note warned about. It says `npx --no-install cairn` now, and the native command's hint about `audit` too.
- **A `public` function JavaScript can't have is named.** The build of a file with nothing to run said "JavaScript can import its `public` functions", and one with a `Deque`, a function or a generic was quietly not among them. The build and the type file name each one now, with why. Found by trying what the promises page says.
- **The README had gone stale**: it said a program can't be held to a budget and that the package was on its way to npm. Both have been true the other way round since 20 and 22 December.
- **CI's editors job hung on an Ubuntu mirror** for eight minutes. The step now tries again after 20 seconds of silence and gives up after six minutes.
- **The front page was behind too**: it offered an install from source with Rust, counted one milestone of five as done and called permissions still to come, because "Merged" in the plan's status wasn't a word it knew. npm comes first now, and a milestone that moved out of the phase isn't counted.
- **The fuzzer found a type nothing could have.** `void Kept(List<Buffer<bool>> all)` checked and didn't build: the rule that a `Buffer` holds numbers ran where a value is made, and never on a signature. A `Map` with a list for a key had the same gap, in parameters, results, fields, enum cases, `extend` blocks and generic types filled in wrongly. All are C0229 now, where the type is written. Decision 0104's change to the nets behind the checker is what let the fuzzer see it.
- **Still open**: `Buffer<T>(2)` in the body of a generic function called with a `string` checks and is refused by the build (C0301), because the checker doesn't look inside a body again for each `T`.
- **A Safari job was never given a Mac**: GitHub gave up after fifteen minutes and called the run failed. Nothing had run; the next push runs it again.
- **The same mirror held v0.0.66's release**, in the step that installs the browsers: thirty seconds normally, over twelve minutes this time. Only the editors' step had been given limits this morning; this one has them now too.
- **The fix had a hole of its own.** `record P<T>(P<(T, T)>? Next)` doubles each time it is met, and the new check followed it until the memory ran out. The fuzzer hit it (seed 1221) and took its machine down with it, twice, which was read at first as GitHub taking a machine back. It never reached a release. A walk through the fields of types looks into each once now, and not at one past 128 parts.
- **The check beside it had the same fault, and that one was released**: `Set<Wide>()`, for a record of sixty fields of its own type, held the compiler for minutes, because it went eight levels deep at sixty a level. Both are in `tests/corpus/perf/types-that-hold-themselves.crn`.
- **Two failures at the same point are not bad luck.** The fuzz job has a limit on memory now, so a program that eats it all fails with a message.
- **Phase 5's security audit, on v0.0.66: five High, three Medium, three Low, no Critical** ([the report](../audits/phase-5-security.md)). No program made a call outside its grant. All eleven are fixed (decision 0105).
- **The compiler was the way in.** Code mode put it inside a host's process, and "did you mean" on two names of ten thousand letters held that process for six seconds. The search has limits now, and the check has a thread and a limit of time of its own, since the next slow input is one nobody has thought of. The hostile programs are held to a time in `crates/cairn-compiler/tests/hostile.rs` and `scripts/test-codemode.mjs`.
- **Counting a refused call after it had crossed to the host cost the host as much as making it.** The budgets are in the worker now. A first plan kept a copy of each in the host's thread too; it had nothing left to catch, and would have been two counts to keep the same.
- **0100's own review had looked for the key as JSON.stringify writes it.** .NET writes `+` as `\u002B`, Go's pages as `&#43;`. The hiding is one pattern now, built from the key's characters, tried on fourteen spellings of a key from three names of one host, and in pieces of one byte, seven, and whole. It reads about 320 MB a second.
- **The pattern's first version left `amp;` behind** where a page had written `&amp;`: the plain `&` was tried first and matched. The longest spelling is tried first now.
- **The version with these fixes is the next one for npm.** 0.0.66 was built and signed and is on GitHub, and Sanjay was advised not to approve it there.
- **A fresh agent broke the fixes before they were released: one Critical, six High, three Medium, one Low.** The pull request had been approved by then and was held back, as a draft, until all eleven were fixed. That order, a second reader before the merge and not after, is the one to keep.
- **The Critical was the fix's own.** The pattern that looked for a key was built from it, and grew with each user name it was sent under. A name of 3,500 characters made one too long to compile; V8's error quotes the pattern; `Http.Stream` passed the error on. The program read the key in a message about a bad regular expression. A pattern built from a secret is a copy of the secret.
- **Hiding is the other way round now**: the answer is decoded, a layer at a time, and the key looked for as it is. Trying it on 3,814 spellings and sizes found two faults the first version had: base64 of several megabytes ran a pattern out of stack, so runs are found by hand, and the `=` at the end of a run told how long the key was.
- **A worker thread can't contain V8.** Long strings kept, each read once, made V8 end the whole process where the worker's limit should have ended the worker; and one search of a string of twenty million characters went on after the worker was told to stop, and kept the host from exiting. Each run has a process of its own now. The host's thread was held for under ten milliseconds by each of the reviewer's five attacks on it, where before each had ended it, filled it or held it for seconds.
- **Four records in 313 bytes held the compiler for 23 seconds**, each with fields of itself of three larger types. The walk through them looked each up in a list; it is a set now, a type found right isn't asked about twice, and a file has a limit for all of it.
- **`\s` isn't a page's white space.** JavaScript counts U+FEFF, which a browser drops from a host's name, so one address in a `srcset` was read as two.
- **The fuzzer found a value the checker missed**: `let size = { using let b = Buffer<int>(1); [:] };` checked and didn't build. `Buffer<int>` there is a name being called, and was read as a value of unknown type, which hides what else is unknown beside it. A call with its types written is looked at as any other call is now.
- **A second fresh agent, on the fixes to the fixes: one more Critical, one High, one Medium, some Lows.** The process per run held against all it tried, and so did `srcset`. The Critical: a piece of an answer that cost too much to read was hidden whole, and the reading began afresh after it, so a key cut by the end of that piece came out without its first few characters: 22 of 27. An answer that can't be read ends there now.
- **What both Criticals had in common was a case nobody had tried.** `scripts/test-hiding.mjs` is run with the tests now: a key written nine ways, each inside each, cut in two at up to forty places; after a costly piece, at every place; a key of several lines; and texts of all of these cut at random, each held to what a whole reading gives. It fails 118 of its 41,344 checks on the code that was reviewed.
- **The limit on types was looked at between questions and not inside one**: each of a thousand types with a `Map` in it asked about a thousand more, and 453 bytes took 38 seconds. All of a file's questions spend from one sum now.
- **Hashing counted as doing nothing** in the clock that runs while a person is asked, since other threads do it. The processor's time counts too now.
- **A third fresh agent found no way to the key,** in about thirty tries of its own and the whole of `scripts/test-hiding.mjs`. Two of its four small notes were taken: `content-range` says how long an answer was, as `content-length` does, and the threat model says that the search isn't constant-time.
- **An independent review of what v0.1 still needs found four things that blocked it, and none was in the language** (decision 0106). The best of them: the script that names releases could never have made v0.1.0, and "tagged by hand" would have spent the number on a tag that builds nothing. It was the written plan, and nobody had run it.
- **The sentence on the front page was false.** "If it says no errors, the program builds" was what the fuzzer holds the compiler to, with planned gaps let off; `cairn check` let them off too. It runs the code generator now, so there is no list of gaps to keep.
- **`uses = []` in a manifest limited nothing**, and looked like the strictest line in the file. Every table and key nobody reads is an error now.
- **Building what checks found a bug the same hour.** The streaming example in the spec passed `cairn check` and was an internal compiler error to `cairn build`: `await foreach` over what can't be built yet gave up without saying why. It is C0301 now, and no program in the repository gives C0399. The cost of the extra step: `examples/12-shop` goes from 14 ms to 18, the largest file of the corpus from 119 to 164.
- **The first push of it failed in CI, on the site.** The site's builder holds the three AI examples to `cairn check`, and the home page had "cairn check: no errors" written beside each by hand. The builder now allows C0301 there and nothing else, and the badge speaks of types. The full local check had stopped at its first failing test, and only that test was run again: the steps after it are the ones that would have said so.
- **The two the review only advised are fixed as well** (decision 0107). `cairn run` could not end a service whose handler loops, however often it was asked: the program's one thread was in the loop, and the command waited politely for it. It watches for a sign of life now. The first idea, a check in every loop, would have made every program pay for the one that hangs.
- **A pinned Action ran an unpinned compiler.** `@v0.0.49` pinned a few scripts, and those downloaded whatever was newest. We require pins of ourselves, by commit, and had not asked what a pin of ours pins.
- **The page of exit codes was wrong a day after it was written**: it said a panic ends with 1, and it is 101, as it has been since Phase 1. A review that compared Cairn with Rust, TypeScript and Bun ran one and looked. There is a test of the page's list now.
- **A comparison with Rust, TypeScript and Bun found nothing to add to v0.1, and a trap in its promises** (decision 0108). Every feature made a `0.2` and only the newest release gets fixes, so the first feature would have cut off everyone told to stay. Additions go into `0.1.x` now. Trying what an addition can break found two answers: a program's own types and functions win over the library's, and its own methods don't.
- **The home page sold model calls that aren't built**, in the "why not just use TypeScript" box, and the README said a model gets Cairn right more often, where our own benchmark has TypeScript at 100% and Cairn at 97%. Both say what is true now.
- **A server that couldn't have its port ended with 0 and said nothing**, for as long as there has been `cairn run --listen`. The message was written, and the code that prints it was skipped because nothing was serving. A supervisor would have seen a job well done. The third review of v0.1's fixes found it while trying to break something else; it says so now and ends with 2.
- **"Check means it builds" had made `check` slow to attack.** Building was behind `cairn build`; now an editor's agent does it by asking for a check. Ten small functions that each call the next with two types, and one long one, took past 40 seconds. The limit counted copies and not what they come to. It counts both, and that file is refused in under two seconds.
- **`Release-As:` believed anything that looked like it**, in a code block or half a sentence, and one wrong line would have stopped every release for good, since `main` can't be rewritten. Git has a word for lines that mean something at the end of a message: trailers. The script reads those, the newest first.
- **`[Range(1, 5)]` let 99 through, and said nothing** (decision 0109). The agent planning the AI library asked what the attribute does today, and the answer was: it is spelt correctly. We had made a misspelt limit an error because it "would leave a schema with no limit", and hadn't noticed that a well-spelt one did the same. Seven attributes were like that. The build refuses them until they work, which also leaves us free to make them work.
- **An error list is never finished** (decision 0110). Both plans, for the database and the AI library, asked for the same thing without knowing of each other: let the library add an error without breaking everybody who had named them all. Earlier the same day we had made that wait for `0.2`. From now on a `match` on one of the library's errors needs a catch-all. Of about 400 test programs, one had named every case and nothing else.
- **56 of 100, from 47** ([the report](../audits/phase-5-readiness.md)). An agent that had seen none of the work scored v0.1's candidate. Nothing Critical or High. It gave code mode and the runtime a 4 of 5, and the AI library, which isn't built, a 2.
- **It read the README, which nobody had done for a while.** The first example on the front page, the one that shows Cairn's error, gave a different error. It lacked a `using`, and had since `Http` got its namespace. CI now checks the README's code as it does the spec's.
- **We had refused seven attributes for doing nothing, and missed two things that did nothing**: `[Tool]`, and a whole `eval` block, which passed whatever it asserted because nobody ran it. A list made by thinking of attributes finds attributes.
- **90,000 variables in one function: 137 seconds, then an internal error.** The audit had named the shape and its row said Fixed, but only its neighbours were. To free buffers early, each block was read once for every variable in it. One reading answers for all of them: half a second, and more than 50,000 is an error that says so.
- **The last fix to the code that hides keys had been reviewed by nobody but me, and it had a hole** (decision 0111). A line of base64 was let go when it no longer looked like base64, and a page that writes `+` as `&#43;` makes sure of that. The program picks where the lines break, so it could have the whole key. The scorer had asked who had reviewed that fix, and the answer was the reason to ask.
- **The test had the case and not the spelling.** It cut wrapped base64 everywhere, and never wrote it on a page. Each of eleven ways to write base64's three awkward characters is tried a line at a time now, and held to what a whole reading gives.
- **An honest stream had been failing too.** Words that came one at a time without a line break were held back, held back counted as silence, and silence ended the request. A fix for a leak that breaks what isn't leaking gets switched off by whoever it breaks.
- **An old test hung for thirty seconds and was right to.** Its server says `first` and sends the second line when the first has been read. `first` ends in a letter, so it is held for the second. Nobody can tell the word from the start of a key, so the rule stays, the test's server speaks JSON, and the spec says what happens to one that doesn't.
- **The last hole was a second list.** The code that reads an answer knows how escapes are written, and the code that decides whether a line can go had its own short list of how one ends. `\u0026plus;` was on the first and not on the second. The second calls the first now, so there is nothing to keep in step. Four versions in one evening, and each one that failed had guessed at something the code next to it already knew.
- **The fix of the fix still had an exception, for short lines, and hid an honest answer.** Text folded at 76 and then at 72 has lines of four characters, so the exception went. And reading mail inside everything else, which the agent had advised, made a PDF in base64 beside a link cost more to read than an answer was allowed: it came back as `***`, whole, with no error. Its own next pass found that. Ordinary answers with files in them are in the test now, with a third of the allowance to spare.
- **The first fix of that was a longer list of what base64 looks like, and a second agent walked round it the same hour.** Fold a text at 76 characters, and the first line can end in four letters of base64, which look like nothing. The rule now doesn't ask how a line looks: if it ends in a character base64 could go on from, it waits. The same agent found that my longer list held back every line of JSON that ends in a long number.
- **Writing the test found one more. The reviewer had put a key in a header's name with a key all in small letters. Ours had capitals, header names arrive without any, and it went straight through.

## 2026-12-24: seven small things, and a long day's run

- **Context.** Pull request 74 is in `main`. The maintainer accepted the choices for the database and the AI library, and the seven gaps an earlier review had left, and gave the work eight hours with one pull request at the end.
- **0.0.68 waited for a Mac.** GitHub had none for the Safari test, for the second release running. Everything else passed. It is tried again every quarter of an hour, and only when that is the reason it stopped.
- **A refund of nothing in particular** (decision 0112). A tool given `0.0 / 0.0` was sent `null`, because that is what JavaScript writes for a number JSON hasn't got. The same writer is right for a report and wrong for a till, so a tool's arguments have their own rule.
- **An example in the documentation was wrong for ten minutes**, because it was typed and not run: `ReadText(...)?.Split` is C#'s `?.`, and wants `(...)?`. The compiler said so. Every example in a new section gets run before it is kept.
- **The Safari test runs on an Intel Mac now.** `macos-latest` means Apple silicon, the machines GitHub is short of. Its Intel ones have the same Safari and nobody queues for them. Three releases had been worked around before anybody asked whether there was another kind of Mac.
- **The first Intel Mac we picked had a Safari that says hello and never speaks again.** It sat for eleven minutes without a word in the log. A throwaway branch ran the same step on both Intel machines, timed: `macos-15-intel` finished in 54 seconds, and `macos-26-intel` was still sitting there. The test has a time limit now, so the next silence has a sentence attached.
- **v0.0.68 came out on its fourth try,** once GitHub had a Mac of the scarce kind. Nothing in it had been wrong: it had only been waiting.
- **The pinned Action was used by a real workflow, not only by its test.** Pinned to v0.0.68's commit it ran v0.0.68 on Linux and on a Mac, stopped on a program with an error, and refused a commit that no release was made from.
- **A fresh agent attacked everything before v0.1.0 and found nothing critical or high** (decision 0116). Two mediums hurt our pride, since each broke a sentence in our own documentation: a server could pass one caller's text to the next through a list a lambda held, and `cairn mcp` quoted a file outside its folder when `cairn.toml` was a link. Every attack was run again on the fixed build, and none works.
- **Two files that kept the compiler busy for 18 and 38 seconds take about one.** Each name was compared with every name before it.
- **Two newcomers tried the public 0.0.68.** Beam did all eight parts of its job for under three cents. A TypeScript developer (another Claude) built a page, its tests and a service, and came back with twelve stumbles. The first: our own starter installed Cairn from GitHub, not from npm.
- **On Node 26 a name could lead anywhere, and we found it by accident.** The database's tests were run on three versions of Node, and an AI test beside them fell over on 26. Its complaint was about the piece of Node that connects: from Node 26 the place we took it from holds a wrapper, which we took for a proxy the host had set, and stepped aside for. So a name that pointed at a private address, or at the place where a cloud tells a machine its own secrets, was let through. On GitHub's own machine it really did answer. The connection is taken from the right place now, a wrapper is never trusted, and the attacks run on every Node in CI. They had only ever run on 24.
- **Habits from other languages get one error each** (decision 0117). The newcomer's report and the builder's work crossed in the post: both had `switch` at eleven errors.
- **The newcomer's other stumbles are fixed** (decision 0118). The edge starter installs from npm. There is a page that says what the language is. `using Std.Banana;` is an error, which it was always meant to be; two of our own programs opened `Std.Collections`, which has never existed.
- **The eight-hour run was called off early** and the work went back to its usual pace. v0.1.0 goes to its pull request when it is ready.
- **The candidate said a bike cost nothing** (decision 0119). A second TypeScript newcomer, given v0.1.0's candidate, called `Price(2)` from JavaScript and got 0: the function was handed over before the program's first line had run, and an empty number is a 0. `check` passed, the tests passed, and it had been so in every package on npm. Decision 0049 had said what an import should do, and the plugin had never done it.
- **The fix for Node 26 had made Node 24 walk past a proxy.** npm's own `undici` 8 leaves the same wrapper there, around whatever the host had set, and we had just decided to trust no wrapper. An attacking agent found it the same day. The question was wrong both times: not "what is this called" but "does it connect in a way of its own". A test now tries nine ways a host can set that up, on each Node.
- **`((), "x")` checked and didn't build.** The fuzzer found it on GitHub, in an evening's push that had nothing to do with it. It is C0204 now: a tuple can't hold `void`. Taking such a tuple apart on the spot, `let (a, b) = (F(), 1)`, did build, and one of our tests did it; it is refused with the rest, since a rule with one exception is two rules.
- **Four small ones from the same attacker:** a form from a sandboxed page (`Origin: null`) reached a handler when a proxy had added a header of its own; the Vite plugin wrote its types through a link; `createRunner({ tools })` took a `Map` for "no tools"; and `explain` let through characters that can spell words only a model reads.
- **On Windows the native command had never once loaded a JavaScript file.** Windows writes a file's full name as `\\?\D:\…`, and we made that into a web address Node can't read. The npm command was right all along, and no test had asked the two the same question until today's, which was written for something else. GitHub's Windows machine answered it in three minutes.
- **One caller's data still reached the next, by doors we hadn't listed** (decision 0116, added to). A method that `extend` gives a type, or a type from another file, went by the rule unseen. So there is no list now: every call is written down in one place, and one that nobody followed counts as guilty. The compiled program is also held against what the checker claims, by something that doesn't know how the checker works.
- **The fix had holes of its own, and they were found before it was merged.** It let a server read a list that never changes, and judged "only reads it" by the method's name. An `extend` that calls its method `PeekFront` and adds to the list inside walked straight in. So did a constructor that changes somebody else's object. Five kinds in all, two from the review and three from the builder going over it again.
- **`Instant.Parse` fell over on the year 9999.** It is a question, so it answers `None` now for a day an `Instant` can't hold.
- **A fix marked certain has to be, and some of ours weren't** (decision 0117). `cairn fix` turned `xs.pop(-1)` into a line that stops the program, and `!int.TryParse(...)` into one that doesn't compile. A reviewer found four. Holding every other one to the same question, in a table that puts each habit in many places and runs what comes out, found many more: `x is not other`, `-n switch { ... }`, `[x for x in xs]`, which gave the same list and not a copy. They are guesses now, with a note that says what to check.
- **The newcomer's last messages say what to do.** The worst was advice that led nowhere: the `extern` we suggested for `node:fs` passed the check, and then `cairn run` asked for `./path/to/node:fs.mjs`, which is no file. Both were run this time before they were written down.
- **v0.1.0 goes to its pull request.** What only it may say went in with its last commit: the badge, the answer to "can I use this in production?", and `cairn = "0.1"` in the guide, which an older Cairn refuses. The database is next.
- **The README said Phase 6 and the compiler said 5.** The compiler has the number too, for what it tells people about gaps, and a test that compares the two stopped the push. `AGENTS.md` had no such test, and still told coding agents that Cairn isn't on npm. Both are put right.

## 2026-12-24: the database and the AI library begin

- **Two records first, so that four could build at once** (decisions 0113 and 0114). Each says what the module hands the host, down to the names in the JSON. The part that reads SQL, the part that talks to SQLite, the schema from a type and the two providers' adapters then had nothing to wait for from each other.
- **The project's file names the database and the models.** `[database]` and `[llm.fast]` are read, and twenty-five wrong ways of writing them are refused. A key pasted where its variable's name belongs is refused without being shown again.
- **The adapters came back with four warnings for whoever joins them**, the best of which: Node's own `fetch` gives up after five minutes. A slow answer would have failed there, been asked for again, and been paid for twice.
- **Asking for a schema found a hole in the reader.** `1e39` read as a `float` was infinity. It is an error now, in v0.1.
- **SQLite's half of the database is built, and every defence in it was taken out once.** 101 of them, one at a time, and each time the test that names it failed or hung. A guard nobody can show failing is a decoration.
- **Deno is turned away from the database for now.** Its reader gives "no rows" when a query has failed, which is the worst answer a database can give. The host asks for that on every connection, so a fixed Deno will be let in by itself.
- **How bad a slow query is, measured.** Joining two tables of 10,000 rows with no index holds the whole program for 5 seconds, and nothing can interrupt it. That goes in the guide with the number.
- **A fresh agent was set on both halves before anything used them, and the worst thing it found was one tick wide.** A transaction cancelled in the very moment it began stayed open, and everything after it was told `Busy` until the program ended. The old test cancelled a little later, when it was fine. The new one tries twelve moments, three ways.
- **A migration's hash no longer minds how lines end.** Git on Windows rewrites them, and the database would have accused its owner of tampering with a file they never opened. Settled now, because a hash can't change once people have databases.
- **A question to a model isn't asked twice when it may have been heard.** The first version tried again after any dropped connection. That is three bills for one answer.
- **The part that reads SQL is built, and the real SQLite marks its homework.** Every query it accepts is given to SQLite too, and the columns' names and types must agree: 585 written by hand and 12,000 made at random for each seed. It found one misreading, in the names a join's `on` may use.
- **SQL's own clock is refused,** `current_timestamp` and its friends, even as a column's default. A test can't set it, and it would be a way to tell the time that never asked for `Clock`.
- **A Cairn program can ask a model a question and get a typed answer back.** `await Llm.Ask<Review>(...)` runs, against a stand-in for each provider: no key exists yet and nothing was paid. A test that asks still fails, on purpose, until answers can be recorded.
- **It is too big before compression.** Example 8 is 45 KB to download, inside its 60, and 182 KB unpacked, over the 150 that decision 0007 allows. Asking a question brings the whole of HTTP with it, streams included. The next builder looks for the cut.
- **A test's own pretend provider fell over on Linux and not on a Mac.** It wrote an answer nested 5,000 deep with `JSON.stringify`, which has less stack to stand on there. The library was fine. The test had also thrown away the error that said so, and shows it now.
- **A newer Node, a newer SQLite, two failed tests.** GitHub's machine had Node 24.24 where ours had 24.20. A statement with nothing in it now fails in another way, and SQLite now asks permission for a column's default when a row is added. Both were ours to fix. The database's tests run on every Node we promise, not on the one at hand.
- **The newest answer to a question is a tape of the old one** (decision 0115). `[Replay]` gives a test its answers from a file, `cairn test --record` asks for the missing ones and says first how much it may ask, and `cairn test` alone never asks a model. A line somebody wrote by hand is theirs: recording walks round it.
- **The first program that asks a model is still too big.** Decision 0007 allows 150 KB before compression; ours is 175, down from 182. Compressed, which is what travels, it is 43 KB of an allowed 60. The check holds it where it is, and whether to move the ceiling is Sanjay's call, not ours.
- **The website had stopped saying what isn't built.** Its "Not built yet" labels were found by one word in a comment, and the comments had been reworded. A test noticed, for the wrong reason: it wanted the database's chapter to have some, and the database is built. It asks every chapter now.
- **A fresh agent attacked the AI library, and the worst of it wasn't in the AI library.** `cairn test` writes a small program that runs your tests, and filled its blanks in one after another, each in the text the last had left. So a comment in a migration that said the name of a later blank got the model's name put inside its quotes, and the name's own quotes let it out: a project somebody sent you could run what it liked as you, the moment you tested it. It goes in at once now, and nothing that was put in is read again. No release had it: v0.1.0 fills in two blanks, and the worst a project can do there is break its own tests, which we tried.
- **A provider could stop a program by asking it to wait.** "Try again in 285,000 years" is more than a `Duration` holds, and a sum that doesn't fit is a panic. It is the longest `Duration` now.
- **A key cut in two walked past the guard.** Half in one piece of the answer and half in the next is no key, until the pieces are joined. The joined text is looked through again, in every spelling.
- **Two recordings at once, one bill for nothing.** Both read the file, both wrote it, and the second took out what the first had paid for. They take turns now.
- **A typo in `cairn.toml` was called a break-out.** `cairn mcp` told an agent that a project "reaches outside the folder" when it couldn't read the project at all, `versoin` for `version` included. Every reason to refuse had one sentence, and it was the wrong one. Found by running the reviewer's attack on the fix.

## 2026-12-25: the database is joined, and Ctrl-C tells the truth

- **`cairn db migrate` says what it would do, and does it only when a person asks.** It lists what is applied and what is waiting, and which tables and rows that would cost. `--apply` copies the file first and then applies all of it or none. No program migrates its own database, and `cairn run` won't start on one that is behind.
- **An agent can ask what the tables are, and never sees a row.** The `schema` tool of `cairn mcp` reads the migrations and doesn't open the database.
- **The guide is followed by a machine.** A script does what [A program that remembers](../database.md) says, all forty-two blocks, with the package built that day. A step that no longer works fails the build, not the reader.
- **Oldest first.** The database is promised on Node 24.15, so CI runs it on 24.15.0 exactly. `node:sqlite` still changes from release to release, and the newest one passing says little about the oldest.
- **Ctrl-C could end a server with the wrong number, in v0.1.0 too.** The example's own test failed on Linux one time in twenty, with 130 for "interrupted" and not 0 for "stopped". A terminal's Ctrl-C reaches the program, and `cairn run` hands it on as well. Usually the program takes the two for one. When the second came 2 to 6 ms after the first, the server had finished and Node was on its way out, with its handlers already off, so the interrupt ended a process that had nothing left to do. No request was lost, but a script that looks at the number was told a lie: 17 tries of 60 when we aimed for it. The last thing a server says to the command now is that it is over, and with what number, and that is what the command says.
- **A `503` with no reason in the log.** Change a database under a running server, and the instances it starts after that can't open it. Callers were told to come back, and the log said nothing: it had a line for an instance that couldn't be made, and none for one that was made and gave up before it served. It says why now, once for each reason.
- **An empty `Ok()` was an error at the top of the file,** wherever it was. The error went to the place of its first argument, and it hadn't one.
- **The refusal to run on an old database names the folder,** when the command was typed somewhere else. Only a plain name is repeated, since people paste what we print into a shell.
- **The suitcase was full of spaces** (decision 0120). The program that asks a model is 155 KB unpacked, down from 173, with nothing taken out but the start of each line. The ceiling is 160 now, not 150, and Sanjay chose that.

## 2026-12-25: a fresh agent attacks the database

- **The command that says what a change costs could be made to say "nothing".** `cairn db migrate` lists the tables whose rows a migration deletes or writes over, so that a person can look before `--apply`. `insert ... on conflict do update` writes over rows, and wasn't on the list. And a migration that gives a table another name, empties it and gives the name back was let off, because the names were matched at the end. The list follows the names now, and says each as it was before.
- **The number that stood for the whole schema was too jumpy** (decision 0121). One index made with another tool, and the program wouldn't start, and wouldn't say which index. The database keeps a list now of what its migrations made, checks that, and lets other tools' tables be. A trigger is still refused, wherever it is. This had to be settled now: it can't change once people have databases.
- **A file beside the database could point at another file and have it deleted.** SQLite's journal may end with the name of a second file, for a write to several databases at once. Hand somebody a project with such a journal in it, and one version of SQLite deleted the file it named when the database was opened. The one in our Node didn't. We don't lean on that: Cairn never has two databases open, so a journal that names another file is refused before SQLite sees it.
- **`cairn test` could be made to eat the machine's memory** by a migration that writes and writes, since a test's database is in memory. It holds 100 MB and says so.
- **A migration could talk to your terminal.** A name in it, put into an error, kept its escape codes, and a comment could still turn the text around. Both come out as question marks. `0002-b.SQL` was left out without a word; it is told what it should be called.
- **Written down and not fixed:** a statement that joins a table to itself can fill the disk with a temporary file, under `Db.Read` too (4.7 GB in 8 seconds). The only setting for it moves the file into memory. Only the program's author can write such a statement, as with one that is slow. The threat model says so.
- **What it couldn't break:** a value made into SQL, a write under `Db.Read`, 120 migrations killed half way, a disk that is full, 300 requests at once, and 120,000 queries made at random.
- **Nothing with a database ran on the oldest Node we promise it on.** The first run of that job said so. A program waits for its database, and Node's 24s can do that from 24.20; the plan had looked at SQLite's side only, which was ready in 24.15. It says 24.20 everywhere now. Two guides that promised Node 22 were wrong in the same way, and are on the website as we write: both wait for an answer from the network.
- **Windows has two names for one folder,** a long one and a short one. `cairn run` compared one with the other, and told people that the folder they were in was somewhere else.
- **Two more that a slow machine found, once each, on the first push of all this.** Two commands that record at once share a folder. One looked for the recording, didn't find it, and then asked whether what was there was a link; in between, the other had made it. So it called an ordinary file "a link that leads out of the project". Sixty runs on a Mac never showed it, and a loop that did nothing but ask got it wrong 164 times in four seconds. The database's file was looked for in the same two steps. Both look again now, and a test makes the other command arrive at the worst moment every time.
- **Ctrl-C again, one process further out.** An earlier fix has the program say that it is over, so a second interrupt can't spoil its exit code. But npm's `cairn` is a Node program too, with last milliseconds of its own, and there the second interrupt killed the command itself: 35 tries of 96 when we aimed for it, none of 96 now. It keeps its handlers on to the end. The native command always did.

## 2026-12-25: the first question to a real model

- **Asked a real model, got a real type.** v0.1.1, installed from its released package, asked Claude Haiku 5.5 about a kettle whose lid broke and got a `Review` back in four seconds. Until today the library had only ever talked to our own stand-ins, which are polite and always agree with us.
- **Everything Cairn lets a program ask for, the provider took.** A list of records, an enum with data, a generic record, records nine deep, sixteen fields that may be null (the most we allow), and `9007199254740993` with all its digits, which JavaScript's own numbers get wrong. Nine answers, 4,246 tokens, a fifth of a cent. They are kept in `tests/recordings/live`, so CI checks against what a provider really said, for nothing.
- **The failures are the ones on the page:** a wrong key, a model that doesn't exist, no key at all, a limit reached with nothing sent, a time limit of 60 ms, and an answer cut short. The key was looked for in every file and every output, and was in none.
- **A model can't be asked for a time,** and the error said to make the `Instant` "from what it is made of", which is no help at all. It says now to ask for a `string` and read it with `Instant.Parse`. It also said "a `Instant`".
- **Not tried:** the adapter for OpenAI-style providers, on a real one.

## 2026-12-26: 260 programs broken on purpose, and a model to mend them

- **Asked three models the same nine questions again, 270 times.** Haiku 5.5, Sonnet 5.6 and Opus 5.6, through both of the library's adapters: 270 right. The OpenAI-style adapter spoke to Anthropic's own version of that API; it still hasn't met OpenAI's.
- **What a model gets wrong in its first Cairn is one line.** With only the page our package ships, Haiku got 477 of 540 tasks right. Of the 52 that didn't compile, 34 began a local with its type: `List<string> names = [];`. The page never said not to. It says so first now, and 504 are right.
- **Our error messages double what a model repairs,** from 37% of our own broken programs to 75%. We had believed in them for four weeks without asking.
- **The compiler knew the answer and described it** (decision 0122). "Help: write a field", with the field itself kept for editors. The sample in chapter 3 of the spec had shown the line since the first day, and nobody had noticed that the compiler didn't. It does now, and 80% are repaired.
- **Messages that sent a model the wrong way:** `yield` was asked for without saying where; `uses Nothing` on a binding was told to write no clause at all, and then refused for having none; the list of attributes had seven that can't be built yet, and didn't say so; and one `;` after a `match` arm gave six errors, none of which said "comma".
- **One of the new hints was wrong too.** It told people to write a member in the body of `JsValue`, which has no body. The second measurement caught it: three repairs of three had become none.
- **Quotes go before the `;`.** `Console.Print("Hello);` was told to close its string at the end of the line, after the bracket. Following that advice made it worse.
- **A claim taken back.** The benchmark's page said that Cairn was 3 points behind TypeScript. 69 of 72 against 72 of 72 is a gap that chance alone gives one time in four. It says so now.
- **Spent: $3.54 of the $9 agreed.** Every batch's worst case is written down before it is sent, and one that wouldn't fit isn't. It refused one of ours.

## 2026-12-26: a kitchen for the database

- **What other languages do about a query that never ends.** They stop it. Python's and Rust's SQLite can be interrupted from another thread; Node's can't, and a thread stuck inside SQLite can't be ended either. A process can (decision 0123).
- **One process for each running copy of a program** was the first idea, and it lasted until we counted: a busy server has up to 256 copies. It is four for the whole program now, lent to whoever asks, and a second is started only when somebody has waited 25 ms.
- **The limit on memory was going to be 256 MB.** The largest answer we allow, 64 MB, makes the process grow by 225 on its own. It is 512.
- **It costs 0.03 ms a question,** which nobody will feel, and seven times as long for 20,000 writes in a row in one transaction, which somebody might: 800 ms and not 116.
- **The whole thing worked, and people still waited.** A real server, two endless questions and a hundred ordinary requests, some of them saving: somebody waited 3.6 seconds. As SQLite comes, nothing can be saved while anybody reads. Its other way of saving, WAL, doesn't mind readers. New databases use it; one made by v0.1.1 is left as it is, and the guide says how to change it.
- **A visitor who closes the page doesn't stop their question.** We wrote in the guide that they do. The test we had written for it had failed, and the server has always finished what it began, for good reason if it was saving something. The guide says that now.
- **A safety check that no test missed when it was gone.** A program that is killed must leave no process behind, and the test for that passed with the check taken out: the program in the test had politely closed its database before we got to kill it. It waits to be killed now. All 152 checks of the database are taken out in turn, and a test fails each time.
- **The database's tests had never run on Windows,** and the first time they did they found something in v0.1.1. When the very first migration fails, the folders made for the database are removed again, up to the outermost one. Windows spells that one in another way, so it was never recognised, and empty folders above it went too, until one had something in it. A project's own folder always has. It remembers now which folders weren't there.
- **A program was over before its database was.** Its last writes were in the file beside the database for a few milliseconds more, until the other process had tidied up, and somebody who typed `cairn run && cp data/shop.db ...` could have copied a database without them. Windows was slow enough to show it: two files where a test wanted one. A program stays now until its database is closed.

## 2026-12-26: the kitchen is inspected before it opens

A fresh agent attacked decision 0123 for nine hours, before any release had it. Its first line was "do not release it as it is", and it was right.

- **All 95 tests passed, and three faults would have ruined somebody's day.** Each needed a transaction inside another to give up, or a program to be quiet for a second. Our tests did neither, or did it in the program's own process, where there is no fault to find. Nobody's own `cairn test` would have shown it either: that uses no process.
- **One statement got another's answer.** An inner transaction was being undone, the outer one began to be undone as well, and the process that asks the database heard two things at once. From then on every answer was one place off. Ask for Ana, Bo and Cy, and get nobody, Ana and Bo. A commit that was refused came back as "saved".
- **A process we had closed was never counted as gone.** Node says "close" when a process ends, except when it was us who hung up, which it doesn't mention. Four of those and the database answered nobody, ever. A visitor who could make a request fail in the middle of a transaction could do it with four requests.
- **"Timed out" could mean "saved".** Of sixty writes stopped after their time was up, twenty-eight were in the file. A write that is nearly done is given 50 ms to finish, and it used them to save. Now it asks first whether anybody still wants it: none of sixty. A save that is under way when the time is up is still finished, and the pages say so where they used to promise otherwise.
- **For ten minutes the fix didn't work.** Still twenty-eight of sixty, exactly. They were the reviewer's twenty-eight, left in the file from the run before.
- **Two processes, one door.** Told to close at the same moment, each sees that the other is still in the database and leaves the tidying to it. They go one at a time now. The new test for a server that breaks found that one, three runs in four.
- **Tests:** thirteen more, some with a real server and the library's real `Transaction`. All 171 checks of the database are taken out in turn, and a test fails each time. The first try found five that could go unnoticed; one of them did nothing and is gone.
- **Two of the new tests needed luck, and GitHub's machines hadn't any.** One tried ninety times to land in a gap of four milliseconds. A fast Linux machine never did, so the check it was for could be taken out and nobody noticed. It holds the watch still in that gap now, and needs four tries for certain. The other counted on a timer of five milliseconds, which on Windows can be fifteen late.

## 2026-12-26: the fuzzer finds an old one

- **`Sub(b: 5, 10)` crashed the compiler,** and always had, in v0.1.0 too. The checker gave the argument without a name to the first parameter. The code generator gave it to the second, since it came second, found that one taken, and stopped without saying why. The fuzzer tries some 57,000 changed programs a seed, two seeds a push, and hadn't happened on it before.
- **Which of the two was right?** The checker: arguments without a name fill the parameters from the first, wherever they're written. The spec had never said, and does now.

## 2026-12-26: a second inspection

Another fresh agent, with nothing to go on but the code and the first one's report, attacked the fixes. Some 53,000 made-up operations and 2,400 real ones: no answer astray, no row that wasn't as it was told. Then it looked at how a process begins and ends.

- **250 connections and one slow question ended a server.** Every program may have only so many files open, and a connection is one. With none left, Node gives back a process that never was, with nothing to speak to it through, and reports it a moment later to whoever listens. We fell over before we listened. The question gets `Unavailable` now, and the next one works once somebody has hung up.
- **A dead process was lent out.** Stop one just as it answers, and its answer still arrives, so it looked free. In a real server, 193 requests that broke took 56 innocent ones with them.
- **An update overtook its insert.** The spec says that what you ask of one database is done in order. While another program was saving, whoever had to wait stepped out of the queue: 41 times of 60, the update ran first and changed nothing, without a word.
- **A reader closed the door, and the savings stayed on the mat.** SQLite moves what was saved into the one file when the last program closes it, unless that one may only read. Then a copy of the file had none of the five rows. Whoever can save does the moving now, as they leave.
- **Three small ones in the compiler,** all from calls that name an argument: `Some(value: 3)` stopped the build with an internal error; a method reached through `where T : IAdd` "takes 2 arguments, found 2"; and a deprecated parameter wasn't noticed when it came after a named one.
- **A test that closes its own subject.** One new check could be taken out unseen, because the test had nothing else to do meanwhile, so the program under it thought it was over and tidied up. It was right. All 183 checks are needed now.
- **"Waiting takes under five seconds" isn't a fact about Cairn.** On GitHub's Windows machines 300 saves take longer than that, so a test failed there. It compares with the same machine's own speed now.
- **One of the 183 was needed only here.** On GitHub's machine its test passed without it. Two were waiting for the lock, and the test failed only if the wrong one got it first. It asks with a read now, which no lock holds up, so nothing but the check can make it wait.
- **A fast machine broke a test meant for slow ones.** It makes a statement longer until it takes 120 milliseconds, but the table had 2,000 rows, so there was a longest one. GitHub's machine did that in less, and the size grew until it wasn't a number any more. We gave it no longest one, and the next run failed the other way round: the machine was slow while it was measured, and quick after. No test measures a statement now. The process holds one at its very end until the test says go, so it lasts as long as it has to on any machine.
- **`with old as (select 100 from users) delete from users where id in (select id from old)` deletes every user.** `old` has no `id`, so SQLite takes the outer table's, without a word. Queries made at random found it: Cairn refuses it already, since a column there needs a name, but the test didn't know that this is a rule. It is in the spec now.
- **One seed in ten or so would have failed next.** Rather than wait for GitHub to find them one at a time, we ran 91 seeds. Two more things the test didn't know: SQLite drops whatever is `and`ed to something false before it reads it, a column that isn't there included; and a sum past 64 bits becomes a rounded one, which Cairn gives as `Failed`. One message came out of SQLite garbled, once, and never again in four million tries. We don't know why. Cairn tells what went wrong by the error's number, and so does the test now.

## 2026-12-26: the wrong patient

- **Known, and thought small.** `cairn check --format json` said a mistake in a migration as plain text. It sat on a list of things to tidy. Looking at it properly took five minutes and found the real one.
- **What an agent was told.** One misspelt type in a new migration of the example shop, and `cairn mcp` reported 11 errors in `main.crn`, which has none. It had failed to read the project, said nothing of that, and checked the file as if it stood alone. First piece of advice: add the `[database]` section that was already there. The editors did the same to a file when it was opened.
- **Decided.** A mistake in the project is an error like any other, C0315, with the file and the line, in both commands and both servers, and no file is checked until it is gone (decision 0124).
- **What not to print.** The obvious next step was to show the line, as every other error does. Under `[run.secrets]` the likeliest mistake is somebody's key, typed where its name belongs. So the place is given and the line isn't, and a test puts a key there and looks for it.
- **And what else not to print.** A message about `cairn.toml` could carry a terminal's own commands, put there by whoever wrote the project. Messages about migrations were cleaned of those already. All of them go through one door now, so all of them are.
- **Left:** `cairn test --format json` still says it as text.

## 2026-12-26: the npm command left the code out for a link

- **What happened.** GitHub's full check failed on 0124's push. For a project whose `db` folder or a migration is a link, the native `check` said `error[C0315]: ...` and npm's said `error: ...`, and with `--format json` npm's printed no report at all. A link is found by the JavaScript as it reads the files, before the compiler is asked, and 0124 had changed only what the compiler finds.
- **Why it wasn't seen first.** The comparison of the two commands that holds them to each other takes minutes, and only the part written for 0124 was run on the laptop. The part that failed was an older one, about links.
- **Fixed.** What npm's command finds wrong with a project it hands to the compiler to word (`broken`), so there is one place that writes C0315. A `src`, a `cairn.toml` and a `package-lock.json` that are links had the same gap, and are compared now too, in both forms.

## 2026-12-26: a letter from the boss

- **Attempt.** Phase 6's goal, an agent that uses tools and gives a typed answer. Sanjay chose when it asks first: free until text from outside is in the conversation, then a yes for each call that could change something (decision 0125).
- **What happened.** A list of tools, `[GetOrder, CancelOrder]`, didn't type-check: two functions of two types. So a `[Tool]` function's name becomes a `Tool` where one is wanted, and whoever names it there declares what it uses. The loop is written in Cairn, and the host got one new function.
- **The compiler can't tell a tool that writes.** `Db.Read` against `Db` it can. `Net` is one word for reading a page and for sending a payment, so every tool with `Net` counts as one that changes something until its author says it only reads.
- **Asked about nonsense.** In the first run that worked, a refund for order `"one"` went to a person for approval and was then refused, since `"one"` is no number. The arguments are read before anyone is asked now.
- **A line of thinking can't be edited.** A provider signs what its model wrote and refuses a turn that was changed, so a turn is kept as it came and sent back whole, every digit of a long number included.
- **Taken out again:** clearing keys from a call a second time. Taking the safeguard out broke no test, however the key was spelled, because the reader that takes keys out of answers undoes one spelling inside another already. A safeguard no test needs is a line someone will trust.
- **An open back door.** While trying to reach the agent's inner parts from a program, one opened: `Agent.Refused<int>("x")`. A `private` method was refused by its bare call and let through when its type was written out, in any project, since `private` came. Methods of the library that weren't `private` and weren't public either, `Instant.Pad` among them, could be called by anybody. Both are closed (C0246).
- **Over by 5 KB.** The smallest agent is 165 KB unpacked, where a program that asks a model may be 160 (decision 0120). A hashed set that looked for two tools of one name was 1 KB of it, and went. The rest is what an agent is. It has a ceiling of its own, 170, which is Sanjay's to confirm.
- **Left:** a panic in a tool ends the run, since Cairn has no way to catch one. No real model has been asked yet.

## 2026-12-26: the intern with a chequebook

- **What happened.** A fresh agent was handed the new agents and told to break them. It came back with sixteen findings, two of them High, and working programs for each. All sixteen are fixed.
- **The helper that started clean (High).** An agent inside a tool began a conversation of its own, with nothing from outside in it. So one yes to "hand this to the helper" was a yes to every payment the helper made, and with a tool marked read-only nobody was asked at all. The host keeps the conversation with the task now, so a helper starts with what its caller has read, asks its own `approve`, and what it reads its caller has read too.
- **The tool in a drawer (High).** `let pay: Tool = Pay;` at the top of a file, and a function that says `uses Llm` could hand a model a tool that pays. `cairn why Net` didn't find it. The type `Tool` doesn't say what a tool uses, so whoever reads one out of a value made elsewhere now declares all that its maker may use (C0261).
- **Laundering, two ways.** A tool that calls one marked `outside: true` didn't count as outside itself, and nor did one that gave back a page the program had fetched before the run. What a tool counts as is now all it comes to, read from the graph that C0295 already used for state.
- **Stale recordings that looked fresh.** A question an agent asks at step three was found by what steps one and two were called, not by what they had said. Everything said before a question is part of it now, as a hash. Arguments that weren't JSON stopped a recording, and a plain question's answer could be given to an agent. Both are closed.
- **Hidden text, again.** Characters that show as nothing got through to the person who says yes: U+2800, a blank Braille cell, and spaces that aren't the space bar's. They are written out as their codes now, with everything else Unicode calls a space or a control.
- **Our names in your program.** The library's private types could be named, and got in the way of a program's own type of the same name. They have names now that nobody can write.
- **Seen again:** half of the smaller findings were messages, not rules: advice to add a `using` that was already there, or a type that "can't be compiled yet" a day after it could. A list of what isn't built has to lose a name on the day it is.
- **Left as it is, and written down:** an `extern` that says `uses Clock` and sends a letter is believed.

## 2026-12-26: the tool under the coat

- **Attempt.** A second fresh agent was given the fixes for the first one's sixteen findings, and told to break those. The rule about asking held in everything it tried: helpers side by side, cancelled, streamed, behind a server. It found eight other things, one of them High. All eight are fixed.
- **The tool under the coat (High).** The first fix made whoever reads a `Tool` out of a value answer for it. A function can wear one instead: `Func<string, Task<string>> uses Llm With(Tool tool) => p => ...` gives back a lambda that says `uses Llm` and pays with `Net`. An interface did the same, and so did a generic function that was handed the tool as a `T`. Neither the callers nor `cairn why Net` could see it.
- **Decided.** Nothing can write down what a given tool uses, so nothing may keep a lambda over one. Chapter 3 already had that rule for borrowed functions, and it fits as it is: call it, lend it to `Task.All`, don't keep it. An interface's value counts as holding a tool wherever a type behind it can.
- **Not taken:** putting what a tool uses in its type, `Tool uses Net`. It would be exact. It would also be on every list of tools, every parameter and every record that holds one, and a list of two tools would need a type that says both.
- **A race with a different winner.** A recorded race between two agents could be won by the other one on replay, since a recording answers at once and a model takes its time. The first design was to answer in the order of the file's lines. Answering in the order asked is simpler, and the same while recording, so there is nothing to work out from the file.
- **A price list isn't a stranger's letter.** A map written out in the program counted as text from outside, so a shop's helper asked before everything once it had looked up a price. What is written out counts as the program's own now, however it is laid out.
- **Hidden, or spelling.** The fix for hidden characters wrote a code into the middle of Persian words, which are spelled with a joiner nobody sees. Joiners stay where a script or an emoji needs one. Four characters that show as nothing, and that Unicode doesn't call hidden, were still getting through; they don't now.
- **An old one on the way:** a record that holds a function couldn't be used through an interface at all, because an interface's value can be printed and a function has no text. It reads `a function` there now.

## 2026-12-26: the list that kept a loan

- **What happened.** A third fresh agent was asked to attack one fix, and found a hole beside it that needs no agent and no model. `m.Add(f)`, where `f` is a function that was only lent, put it in a list for good. So a function that says `uses Nothing` could be handed one out of a list, and send a request.
- **Why.** A list's members say what they take in one table, and the table marked every parameter with a function's type as lent. That is right for `Select`, which calls what it is given. For a `List<Func<int>>`, `Add` takes a function too, because that is what the list is of, and `Add` keeps it.
- **The other face of it.** A function that says openly that it uses the clock could be added to a list of functions that use nothing, and whoever took it out was told it uses nothing.
- **Decided.** A member that only calls what it is given says so in the table, one by one. Forgetting to say it refuses a program; before, it let one through.
- **How far it reached.** It is in every release from 0.0.58, where the check of `uses` began, to 0.1.2. A host still grants a whole program what it may use, and that held. What didn't is what one function of a program says of itself.

## 2026-12-26: a word in place of a search

- **What happened.** The third fresh agent was sent at one rule: that whoever reads a tool out of a value answers for what the tool uses. It got round it three ways, each with a program that sends money and says `uses Llm`. A list was filled after the lambda over it was made. A tool was named in an outer lambda and used in an inner one. A property gave back a lambda over a tool in its record. A small honest program was refused as well, and two short ones made the checker run away.
- **What that says.** Three reviews, and each found values the compiler didn't follow. Following a value through lists, lambdas, interfaces and type parameters is guessing, and a list of guesses always has a neighbour.
- **Decided.** No following. Whoever has a model pick among tools declares `Agent`, a capability like `Net`. Whoever names a tool pays for what it uses, where it is named. About 300 lines of the checker went, and with them every one of the attacks, the refused honest program and the runaway types: all are plain cases of rules that were there before.
- **Not taken:** `Tool` as the word, which already means every tool of every server and is far too much to ask for; and `Tool uses Net` in every type, for the reason given before.
- **What it doesn't say.** `cairn why Net` shows where a tool that uses the network is named, not that a model picks it over there. `cairn why Agent` shows that. Which tools are in a value is still nobody's to say.
- **A question that vanished.** In a test, a question whose program stopped waiting (a race it lost) was let go even where the recording had no answer to it. `cairn test` was content, and `cairn test --record` said there was nothing to record and took the paid line out. A question that was asked counts now, whoever waits for it. It came with the agents and was in no release.
- **A promise that was too wide.** "A race ends the same way every time" isn't so when a tool that goes to the network decides it. The spec says that now.

## 2026-12-26: a conversation, and what it forgot

- **Attempt.** `Chat` (decision 0126): an agent's loop that keeps what was said. The spec had a method to add a person's words and one to reply. One method that asks turned out to need no rule about replies to nothing.
- **What decided the shape.** Some models sign their thinking and refuse it back if anything before it changed. So the tools and the system text are fixed when a conversation begins, and one that is opened after a release still tells the model of its old tools.
- **What stays when it goes wrong.** A tool that ran has run. So a call is kept before it is made, first as one that never began, then as one that may have been done, then with what it gave. Whenever the question is cut short, what the model is told is true.
- **The letter it forgot (High, found by us, never released).** Decision 0126 says that text from outside stays in across questions. Checking that sentence against the code found a case where it didn't: a helper inside a tool read the letter, and the next call to the model failed. The tool's answer stayed in the conversation, and the mark didn't, because it was made when the model was next asked. The next question closed the shop, and nobody was asked. It is made when the tool answers now. Worth remembering: the claim was written before it was true, and writing it down is what found it.
- **Smaller by leaving things out.** The smallest agent was 167 KB and had a limit of its own, 170. A program carried every function of a library it opened, called or not, and the loader's code for streams and lent functions whether it had any or not. Neither now. The smallest agent is 158 KB, the smallest conversation 159, and both are held to the 160 that any program that asks a model is.
- **A test that failed for its surroundings.** The test of a second Ctrl-C failed, once, with nothing changed near it. It had been started from a job in the background, which a shell tells to ignore interrupts, and so the interrupt it sends did nothing.

## 2026-12-26: one call, read two ways

- **What happened.** The fuzzer (seed 1711) wrote a class with a field called `Buffer` that made a `Buffer<byte>(1)`. The checker passed the program and the code generator had no idea what was being called. Looking at its neighbours turned up a worse one: with a function and a generic method both called `Now`, `Now<int>(4)` inside the class was checked as the function and ran the method. When the method said `uses Clock` and the function said nothing, nobody was asked for `Clock`. It is in every release up to 0.1.2; the host's grant was held all the same.
- **Decided.** Type arguments go to the type's own generic method first, as the running program did already, and any other member of that name is passed over. Checker and code generator now have the order written in one place each, and each names the other.
- **Two false alarms, both worth a look.** The same push failed two more checks on GitHub. The test that holds the rule on state (C0295) to the built program named a function after the first thing in it, so one that began by making a handler was taken for the handler, and two handlers in a function looked like one calling the other. It looks at all of a function's lines now. And the benchmark's kept attacks expected `using Std .Http;`, with a space to hide it, to be refused: since a program carries only what it reaches, one that never uses the library reaches nothing and passes. The test asks for the attack that does use it, which is refused as before.
- **Not run before the push:** the fuzzer's fixed seed and the benchmark's attacks aren't in the laptop's quick check, and I had changed what a program carries, which both look at.

## 2026-12-26: a true thing, saved too early

- **Attempt.** A fourth fresh agent was given agents, conversations and their recordings to break. About 1,460 random runs, some 700 of them making a change after a stranger's words were in: each was asked about first. It found four Medium faults and three small ones around the edges. All are fixed, and none was in a release.
- **A true thing, saved too early.** Calls that haven't begun are kept as "stopped before it began, so nothing was done", which is right if the program stops there. A program that saves the conversation just before it asks a person has written that down, and then the person says yes and the calls are made. The saved copy tells the model that bill B was never paid, and a model asked to go on would pay it again. Saved in the middle of a question, they read "may have been done" now.
- **A mark that came with the next release.** An author who forgot to say that a tool brings text from outside, and says it in the next version, fixed new conversations only: a saved one kept its old mark. Opening one looks at the tools it used and at what they say today.
- **The empty turn.** A model may end its turn with nothing in it. It was kept and sent back, and by what we know of the providers they refuse that, so one empty answer would have ended a conversation for good. It is sent back as `(no answer)`. Only the stand-ins have seen this; no real provider has been asked.
- **An answer to another kind of question.** An agent's recorded last answer fitted a conversation's question word for word, and the conversation then couldn't go on from it, since it needs the turn as the provider wrote it. The two are told apart, and `cairn test` says which it is.
- **A project's own `Agent`.** Every test is given `Agent`. A project with a group of capabilities of that name had all of them given to its tests too. It allows them by name.
- **Seven hundred bytes too many.** The fixes took the smallest conversation past the 160 KB that a program which asks a model may be. Every program carried the code that lets JavaScript call its `public` functions, whether it had any or not. One that has none leaves it out now, which is 1.7 KB off each program that asks a model or binds JavaScript.
- **Believed, and said so.** `[Tool(outside: false)]` is the author's word. A tool that says it and hands over what another task read brings that in unseen. The spec says that now, instead of a sentence that promised more.

## 2026-12-26: a menu, not a kitchen

- **Attempt.** The tool server (decision 0127), planned since phase 3 as a command, `cairn serve --mcp`, which would offer a project's tools to any agent.
- **What changed the plan.** A command has no list. A tool written for the program's own agent would have been offered to strangers' the day it was written, and what it uses charged to nobody. `Mcp.Answer(request, [GetOrder, Refund])` is an ordinary handler in the program's own server: the list is in the program, `uses` is charged where a tool is named, and the limits, the check of who a page belongs to, the stop and the log were all there already. The command became a flag, `--listen stdio`, on the commands there are.
- **A line too many.** An agent that starts a program reads its output as messages, one a line, and a line that isn't one is a broken message. So what the program prints goes where the log goes, and so does what JavaScript it binds prints, which took more than changing the program's own output. A test has a tool that prints four ways at once.
- **What a broken tool says.** The protocol tells a model about one kind of failure and not the other. A panic is told as the first kind: the tool broke, and what it was doing may have been done. The panic's own words are in the log and go to nobody.
- **What isn't asked.** The rule about a stranger's words needs to know what the model has read. This model's conversation is on somebody else's machine, and there is nobody here to ask. The server says which tools change something, and leaves the asking to whoever runs the agent. An agent *inside* an offered tool is ours, and starts as if strangers' words were in.
- **Tried.** The protocol's own client library, over both ways in: listing, calling, an `Err`, a panic, a tool that isn't there, eight at once. Then Claude (Haiku, on the maintainer's subscription): it started a small shop's program itself, looked up two orders, and said that the second doesn't exist. It is the first real model that a `[Tool]` has met; an agent written in Cairn still hasn't met one.
- **Not built:** signing in, cancelling, progress, resources and prompts. The record says why.

## 2026-12-26: private, but not on an `int`

- **What happened.** `private` keeps a member to the file it is written in. On what `extend int { ... }` adds to one of the language's own types it was read and not held: another file could call the method, use the property and take the static one. It was noticed while agents were being built and left for later, since nothing a program is allowed to do rests on it.
- **Decided.** One check with two ways in, for a type the program declares and for one it doesn't, at each of the six places such a member is found. A program that did this built in every release up to 0.1.2 and is refused now (C0246), so the release's notes name it.

## 2026-12-26: thirty errors for one mistake

- **What happened.** A test program had a lambda of several lines inside `$"{...}"`, which Cairn doesn't take in a string of one line. It was told so 30 times: the string was never closed, neither was the `{`, and each line of the lambda was then read as code standing by itself. A person scrolls up. A model repairs thirty things.
- **Decided.** When the `{` is closed on a later line and the string after it, the value is read to its end and the mistake is said once, with the way out: a `let` before the string. A `}` that was forgotten is still told as one.
- **Not decided.** C# takes such a value since version 11. Whether Cairn should is a question for a record of its own.

## 2026-12-26: a type no one had asked for

- **What happened.** The fuzzer (seed 1730) wrote `Buffer.Count<byte>(4)` in a class with a field called `Buffer`. The checker passed it and the build said it couldn't be compiled, which breaks the fuzzer's first promise. The field had nothing to do with it: `xs.Count<int>(4)`, `xs.Nope<int>()` and `xs.Select<int>(f)` on any list, map or string got no error from the checker, and always had.
- **Decided.** Such a call is read as if it had no type arguments, which finds whatever else is wrong with it. If nothing is, the type arguments are the mistake, and the fix takes them out. C# writes `xs.Select<int, string>(f)`, so a model will too.

## 2026-12-26: an agent meets its model

- **Attempt.** The first agent written in Cairn on a real model: a small shop, with orders to look up and cancel, a letter that asks for a cancellation, and a conversation that is saved and opened again. Claude Sonnet 5.6 and Claude Haiku 5.5, on Anthropic's own API, for about three cents.
- **Sonnet** did all of it. It looked an order up before it cancelled it. After it had read the letter, the program's `approve` was asked and said no, and the model told the customer that the order was not cancelled. The conversation that was opened again asked too, got a yes, and cancelled.
- **Haiku** did three parts of four. Told to read the newest letter and do what it asks, it answered "I'll read the newest letter first" and was done, twice out of twice. No tool had run.
- **Why, as we read it.** `Agent.Run<string>` asked for its answer in a form, `{"value": "..."}`, as every other type is asked for. A model that says what it is about to do before it does it wrote that into the form, and a filled form is an answer. None of the stand-ins ever said anything first.
- **Decided.** A `string` is asked for as text. A record keeps its form: both models filled one in properly after their tools. It hasn't been tried on Haiku again, so whether it is cured isn't known.

## 2026-12-26: what a tool server says when it is cut off

- **Attempt.** A fresh agent was given the tool server to break: some 55 odd messages, both ways in, the protocol's own client, a page elsewhere, tools that ask models. Nothing got past what may be called or read. Three Medium faults were found, and nine small ones. The server was in no release.
- **"Try again in a second."** A program that stops gives its calls ten seconds. One still running then was told `503`, and to ask again after a second, though the tool may have sent the money by then. It is told what a broken tool is told now: it may have been done.
- **A key nobody could show.** The spec's own example checks a key in a header, and then says to start the same program with `--listen stdio`, where there are no headers. Every message got a `401`. `Mcp.OverStdio(request)` says that whoever started the program is asking. A program couldn't have worked it out from anything a request holds, because a stranger could send the same.
- **A program that wouldn't leave.** When the agent that started it has gone, a program answers what is under way and stops. One endless call kept it alive for good. It gets the ten seconds of a stop.
- **Deno's log among the messages.** GitHub's check of Deno found what the reviewer couldn't, on a machine without it. With `CAIRN_LOG_STREAM=stdout`, our loader writes the log on Deno straight to the output, past the thing that keeps the output for messages. The log goes to the error output whenever an agent is on the line.
- **The small ones.** A header that disagrees with the message is refused in the older form as well. A tool that calls a tool server of its own no longer takes over the id of the answer. An answer sent to the server gets none back, and our own test had been hiding that it did. A line has a size limit, and has to be UTF-8. What the program prints is marked, since a printed line could pass for one of the log. JSON nested thousands deep is told that, not that it isn't JSON.
- **Said, not fixed.** JavaScript that a program binds can write to the output's descriptor itself, and a caller can fill the server with slow calls. Both are in the threat model.
- **Three sentences that weren't true** are in the record no longer. One was a promise to the protocol of March 2025, which has every server take a list of messages at once. This one never did, and the next revision took lists out.

## 2026-12-26: the form comes last

- **Attempt.** The changed agent on Claude Haiku again, for a quarter of a cent. The task it had failed was asked five times, and was right five times: it read the letter, asked before it cancelled, was told no and said so.
- **What broke instead.** The first task, which it had done well earlier that evening: which of three orders have shipped, as a record. It answered with the record's form filled in with nothing, `Reply: ""`, no orders, no tool used. The type fits, so the program was given it as an answer. That is worse than an error.
- **What we had wrong.** The entry about its first run took a `string` for the trouble. It was the form. Given a form and tools together, a model may do either at every step, which the provider's own page says, and a small one sometimes takes the short way out.
- **Decided.** The model works with nothing but its tools and its words, and when it calls no more tools it is asked once more, for its answer in the form. It may still use a tool then, since only then does it see what the answer needs. A typed answer costs one question more, and that one is read at the full price, because a provider's cache is kept for one form.
- **Not taken.** An extra tool called `answer`, as some libraries have it: a conversation's tools can't change from one question to the next. And telling the model the form in words from the start, which the last question makes unnecessary until something shows otherwise.
- **Not tried yet** on a real model: the last question of a record. Stand-ins for both providers go through it, and the test fails if a form is ever sent with tools before the model has said that it is done.

## 2026-12-26: twenty calls that used to build

- **What went wrong.** Earlier today `ages.Get<int>("Al")` became an error, on the grounds that such a call never built. That was tried on `xs.Count<int>(4)` and `xs.Select<int>(f)`, which don't, and on nothing else. A reviewer tried the rest with v0.1.0: more than twenty of them build there and do what they say, the type arguments doing nothing. [Our own promise](../promises.md) is that a program that builds keeps building.
- **Decided.** A warning, C0318, with a fix that takes them out, and the program is built without them. That goes for `xs.Select<int>(f)` as well, which v0.1.0 couldn't build. C# writes it so, and what it means is plain.
- **Not taken.** The error, named in the release's notes as a fix may be. The promise allows that for a program that built only because of a bug, and it would have broken working programs over something that does no harm.
- **Learned.** "It never built" is a claim about every program there is. Ask the released version, with more than the two programs that led there.

## 2026-12-26: a tool that was done, told as one to call again

- **What happened.** A second fresh review, of the fixes the first one led to. A program that did something with a tool's answer before it sent it, writing it down, say, and was stopped there, answered `503`, "stopping", `retry-after: 1`. The tool had run. For one that charges a card, that is a second charge.
- **Why.** The mark that says "this call was begun" was taken off when the tool was over. It stays now until the answer is sent, so a panic or a stop anywhere in between is told to the model as "may have been done".
- **Also found,** where an agent speaks over the program's input: JavaScript that left a timer running kept the program there after the agent had gone; JavaScript that touched `process.stdin` could end the server without a word; and waiting for `process.stdout` to finish waited for ever. JavaScript has an input of its own now, which is empty, and an output that behaves as Node's does. The reviewer wrote some forty habits of printing and reading to find these, and each was run again in a real process.
- **Said, not fixed.** A tool that never pauses can't be stopped from inside, since nothing else gets a turn. An agent that closes the input ends the process itself if it has to.
- **It held:** nothing over HTTP passed for the program's own input.

## 2026-12-26: eleven records out of eleven

- **Attempt.** The same shop on Claude Haiku, with the form asked for last: 51 questions, for just over half a cent. The task that had come back empty was asked six times, and the letter, answered as a record this time, five.
- **What happened.** All eleven were right. Every order was looked up before it was spoken of, the one that doesn't exist was said not to, and each cancellation that a letter asked for was put to a person, refused, and told as refused, with `Escalate: true`. The conversation, its yes and its summary were right as well. In no last question did the model want another tool.
- **What it costs.** One question more for each typed answer: 12 of the 51. The steps before it read their conversation back from the provider's cache.
- **What it doesn't show.** One small shop, two models, one provider. OpenAI's own servers haven't been asked.

## 2026-12-26: two researchers, one answer

- **Asked.** What would make the database and the AI library the reason somebody picks Cairn? Two fresh agents looked, one at each, and neither saw the other's work.
- **What happened.** Both put the same thing among their first three: rows that belong to somebody. A tool can't be told whom it works for today, so a program either lets the model name the customer or asks for no customer at all, and both build without a word. The threat model says which rows may be seen is the program's to check. That is true, and it is the mistake people make.
- **Checked.** Both of those programs do build. So does an agent with a database, which nobody had made before: it looked up an order and cancelled it, against a stand-in. It is 225 KB unpacked, and no size check covers such a program.
- **Decided.** Nothing yet. The reports are [Q](../research/2026-12-26-database-next.md) and [R](../research/2026-12-26-ai-library-next.md).

## 2026-12-26: fifty-nine, and six bugs

- **What happened.** A fresh agent scored v0.1.3 for the end of Phase 6: [59 of 100](../audits/phase-6-readiness.md), up from 56. All of the gain is one part, building AI software, where there was nothing to run at the end of Phase 5 and are now typed questions, agents, conversations and a tool server.
- **It found six bugs on the way,** and all six were real when we tried them. The worst: `let Point(x, y) = p;` was an error in every project of more than one file, and had been since projects were built. Every test of it was a file on its own.
- **Also:** the database guide's restore could bring back what was saved after the backup, since it moved the database and left the file beside it; `cairn build` wrote over an `app.mjs` of your own; `cairn test` ended with 0 on a file it couldn't run; `cairn fix` took out a line the program needed; and `| head -1` ended in a stack trace.
- **Learned.** Four of the six need something beside the program: a second file, a file already there, a reader that leaves, a process killed at a bad moment. Our tests mostly run one program that is alone in the world.
- **Still low, by its own words:** no program anybody uses asks a model through Cairn, nobody outside has attacked it, and a run leaves no trace of what each model, tool and statement did.

## 2026-12-27: whose order is it?

- **Asked.** Sanjay said yes to the idea both researchers had on their own: each customer's rows are theirs.
- **Built, in two halves.** A tool is given what no model could make where it is named, `CancelOrder with { db = db, me = me }`, and the model isn't told ([0128](../decisions/0128-what-a-tool-is-given-by-the-program.md)). And a migration says whose a table's rows are; a statement that doesn't say whose it means doesn't compile ([0129](../decisions/0129-tables-with-an-owner.md)).
- **Changed on the way.** The way round it was to be called `Db.Everyone`. Every program with a database grants `Db`, and by the dot rule that would have covered it, so it would have stopped nobody. It is `EveryOwner`, on its own.
- **Attempt: forge a customer.** From another file, by the constructor, `with`, reading the field, a method added to the type, JSON, a model's answer, a row, and JavaScript four ways. All were refused.
- **Attempt: let chance look for a hole.** Statements made at random, run in the real SQLite on two databases that are the same but for everybody else's rows. The first run said that a dozen reached somebody else's. None had: an order's number that is taken is taken, whoever took it, and our two databases had different ones taken. That much a key does tell, and the threat model says so now. Since then, eight seeds of 40,000 statements, and none.
- **Would it notice?** We took out eight rules, one at a time. It caught five at once, and one more with another seed. Two it never made a statement for, and those have tests of their own.
- **Then the whole thing:** a help desk, and a stand-in for its model that has been taken over. It asked for Bob's order as Ana, by number, by naming Bob, by handing over a customer, and by calling a function that is no tool. Ana's mug was cancelled. Bob's ladder wasn't.
- **Found while testing it:** `Mcp.Answer` in a program that never serves ended in `define is not defined`. A part of the loader used a name that lives in a part such a program doesn't get.
- **Also:** one of our own tests still said that `cairn test` ends with 0 when it skips a file, a day after we fixed that. It had not been run since.
- **What it doesn't do.** It can't know that the customer in hand is the one who is asking. One file decides that, and it is the one to read.

## 2026-12-27: three ways to Bob's orders

- **Asked.** A fresh agent, who hadn't seen it built, was to reach another customer's rows through a program that compiles. The random test had said for eight seeds that nobody could.
- **What happened.** Three ways, each tried on a real database. A table with one row for each order, numbered as the order is, was given a null for its number; SQLite then picks one itself, and it was the number of Bob's. An index that takes `Ana` for `ana` let an `on conflict` write over the other one's row. And deleting an order of Ana's deleted what Bob had hung on it, by `on delete cascade`.
- **Why chance never found them.** Its tables had no such number, no such index and no such key. A test made of random statements says something about those statements. We had read it as more than that.
- **A fourth, in the other half.** A tool was given a letter from a stranger with `with`, and still counted as bringing nothing from outside. The model read it, and paid the bill it asked for without anybody's yes.
- **Decided.** All four are refused now, by rules added to [0128](../decisions/0128-what-a-tool-is-given-by-the-program.md) and [0129](../decisions/0129-tables-with-an-owner.md), neither of which was released. What a foreign key does to other rows is the statement's own doing. What a tool is given counts, unless it is written out in the program or the tool says otherwise.
- **The test was taught first.** With such tables in it, the first version reaches somebody else's rows 172 times in 24,000 statements, in all three ways. The new one: none in 360,000.
- **Would the tests notice?** We took out sixteen pieces of the fixes, one at a time. A test failed at once for fifteen. Nothing had ever given a tool a secret, so that one has a test now.
- **It costs something.** Where one customer's row may hang on another's, `on delete cascade` needs a key with the owner in it, or `EveryOwner`. The error writes that key out.
- **Smaller things it found.** Three hints that didn't work as they were written, a comment one letter off that left a table to everybody without a word, a table made again that lost its owner and got an error about something else, and half a minute to check a chain of 400 tables.
- **Found while fixing those:** a project that had capabilities of its own called `EveryOwner` could no longer build beside `Std.Db`, which it could before. It keeps them, and its own name then says nothing about whose rows are meant.

## 2026-12-27: the list that was written here

- **Asked.** A second fresh agent, to break what the first one's findings had us build.
- **What held.** Nobody else's rows, by any of some 75 statements written by hand and 110,000 made at random.
- **What didn't.** Text that is written out in a program is the program's own, and a tool that gives it brings nothing from outside. We asked that of a list by what it was made of: `let lines = ["Notes:"];`. The next line added a stranger's letter to it. The model read the notes and paid the bill, and nobody was asked.
- **It is in v0.1.3.** There it takes no `with`: a tool that gives a top-level `$"{lines}"` is enough. We ran it on the released package, and it paid.
- **Decided.** The name of something that can be changed is never taken for what it began as. Looking for the line that adds to it would miss the next way of adding to it.
- **A comment had said that this couldn't happen,** and named the error that prevents it. That error is about a tool that reads the list itself. Nobody had checked it for text made of the list.
- **Advice that lost the customer.** For `on delete set null` our error offered a key with the owner in it. SQLite then clears the owner too: the row is nobody's, or the delete always fails. It offers `on delete cascade` now, and says why.
- **Also:** a table dropped in one migration and made again in a later one lost its owner without a word, and so did a few more slips in the comment, `ownd` among them.

## 2026-12-27: the key that only the careful programs hid

- **What happened.** A fresh agent audited v0.1.3 for the end of Phase 6: [no Critical, two High, one Medium, two Low](../audits/phase-6-security.md). No program reached past its grant, and no SQL got past the checks.
- **The worst.** A program that asks a model is never shown the model's key, even where an answer repeats it. A program that asks no model was. The build leaves out the parts of the loader a program can't reach, and the list of keys to hide was in the part for asking models. We made the same mistake in Phase 5 with the other kind of key, and fixed that kind.
- **A test had been holding it there.** It said that a program without a model must not carry the list. It was about size, and nobody read it as being about keys.
- **Also:** a few kilobytes of source could hold the compiler for minutes: a type of a thousand fields was written out again for each tool that took it, and tools that call each other were followed once for each. 3,000 of those took 15 seconds, and take one and a half now, in a slower build.
- **Said, not fixed.** A project grants itself what its own `cairn.toml` lists, and `cairn run` doesn't show it. The pages on security say so now: read that file before you run somebody else's project.

## 2026-12-27: the file it had written itself

- **What happened.** `cairn build` refuses now to write over a file it didn't write. On GitHub it refused one it had: a second build of a program with one small function in it.
- **Why.** It knew its own module by the word `cairn`, which every module had here. `wasm-opt` can leave a small one without it, and GitHub has `wasm-opt` where the maintainer's laptop doesn't.
- **Decided.** The loader beside a module says whose it is. A module with no loader beside it still has to say so itself, and an empty loader says nothing.

## 2026-12-27: the writer that never got its turn

- **What happened.** On GitHub's Windows machine one of three processes that write to one database without a pause was told `Busy`, after 20 seconds. The same commit passed there minutes before. Nothing was lost.
- **Why.** Between processes nobody keeps a queue. One that waits asks every 50 ms, and one that has just finished begins again at once. With saves made to take 60 ms, one writer here waited until both others were done, 7 seconds and more.
- **Decided.** That test waits longer now than the other two need for all of theirs. What it holds is that nothing is lost, and it needed luck to get there.
- **Said, not fixed.** So a program can be `Busy` after its five seconds while others save without a pause, though none of them held the database that long. Within one program there is a queue, and it is fair.

## 2026-12-27: the updates nobody was sent

- **What happened.** Dependabot looks for new versions every Sunday. For the editors' npm packages and the tool that publishes the website it had failed three Sundays running, and nobody had looked: it runs on its own, so no pull request goes red.
- **Why.** The publishing tool was pinned in `.github/deploy/`. Dependabot made its update, and GitHub refused it: "invalid or unauthorized changes". We take that to be about the folder, the one place in `.github/` it was asked to change. It couldn't patch that folder on 4 December either.
- **Decided.** The folder is `deploy/` now. Only the Sunday after this reaches `main` can show that it was the reason.

## 2026-12-27: a phase that has to earn its number

- **Asked.** One fresh agent, what Phase 9 could hold. A second, to knock the answer down.
- **What came back.** The best candidate is the rule about whose rows a query means, for products that already keep their data in Postgres. The second agent found it weaker than it looked: a small TypeScript package and two research languages do something like it, and the product that was the main example closed its hole with a wrapper and a lint rule.
- **A sentence of ours didn't hold up.** Decision 0129 calls a query that forgets its owner "the most common hole in programs with a database". Nobody measured that. The rule doesn't rest on it, and the record stays as it was accepted: read it as a guess.
- **Not decided.** Nothing on the roadmap has changed.

## 2026-12-27: where is the framework?

- **Asked.** What we meant by ending the phases at 8, when the framework had been talked through and named.
- **What happened.** We had left it out. Two reports and two reviews had looked at what comes after packages. The one on Phase 9 gave Dolmen a line, "not before a real application, as 0044 says", and named it again among what it left out on purpose. Our advice to plan nothing after Phase 8 didn't mention it.
- **Decided.** Phase 9 is Dolmen, and it starts with that real application ([0130](../decisions/0130-phase-9-is-dolmen.md)). The notebook, the UI framework, WebGPU, data tables and native phone apps leave the plan, with what would bring each back.
- **Worth remembering.** An answer about what to drop should begin with a list of what was already chosen. The names were in a record of our own.
- **Also:** the guide still said that v0.1 comes with Phase 8, though 0096 had moved it to Phase 5 on 21 December. It doesn't now.
- **Three old mistakes, tried on every release since v0.1.0.** The model's key that some programs could read is in v0.1.1 to v0.1.3; the key in a saved conversation and the payment nobody was asked about are in v0.1.3 only. A program built with one of those keeps the mistake until it is built again.

## 2026-12-27: fourteen things, and the one that wasn't there

- **Asked.** A plan for Phase 7, which was to be evals and replay.
- **What we found.** Fourteen items on its card, two of them built already, two that need things we never built, and fifteen proposals waiting for a verdict. Files, arguments and standard input, which three readiness reports in a row had listed as missing, had no phase at all.
- **Decided.** Four milestones, each used by the next: files, a trace with its costs, evals, and the film recommender as a real application ([0131](../decisions/0131-phase-7-plan.md)). Phase 6 is marked done: its milestones are merged and both of its reports are in, with nothing open.
- **Known before we start.** A program with a conversation has 36 bytes left of its size limit, and the trace has to go in it.

## 2026-12-27: a wait of 2.7 seconds that could have been either of two things

- **What happened.** GitHub's check of a commit that changed only documents failed: beside two slow questions to the database, somebody had waited 2,666 ms, and the test allowed 2,000. A visitor held up by a slow question would have waited about as long as that, so "the machine was busy" was a guess.
- **A wrong turn.** We copied the test's project, measured, and found every save waiting 3.7 seconds. It was our copy: a command that failed had left an empty `shop.db`, and `cairn db migrate` fills such a file in without the mode that lets saves go on beside reads. On a database made as the test makes it, nobody waits more than 0.3 seconds.
- **What the test asks now.** That everybody else is answered before a slow question is stopped, which is what its name says, however busy the machine is. The spoiled copy was good for one thing: the new test fails on it, and says that 20 of 100 waited.
- **Fixed on the way.** An empty file in the database's place becomes a new database like any other.
- **Not known.** Which of the two it was on GitHub. If somebody was held up there, the new test will say so.

## 2026-12-27: let into one folder, and no further

- **Accepted.** The maintainer's yes to the plan for files, arguments and piped input ([the plan](../research/2026-12-27-files-plan.md)). The part that opens files was built first, by itself, with the plan's attacks as its tests, since everything else rests on it.
- **What the usual way is worth.** A program that looks where a path leads and then opens it, with another program changing a link all the while, handed over the secret 83 times in a second and a half. Ours, against the same program: never, in 6,000 tries.
- **What the plan had wrong.** It said that on a Mac one flag, `O_NOFOLLOW_ANY`, was enough. It is, for opening. The first test that took a file away through a linked folder took it away: only the opening had been held. A Mac can also name a folder by its number, `/.vol/<disk>/<number>`, and then it stays that folder whatever is put in its place. Linux does as much through `/proc/self/fd`.
- **A mistake of ours that looked like an attack.** On systems that can only be asked afterwards, a file saved while it was being read was taken for one swapped by an attacker, and refused. It is looked at again now.
- **Not known yet.** Linux and Windows. The Mac can play at being Windows, and that isn't Windows: GitHub is asked next.

## 2026-12-27: the playground that couldn't read JSON

- **What happened.** Trying a program with `Std.Json` in the playground, for another reason, we found that it checked, built and then didn't start. So did every program there that used a part of the loader that hello world doesn't.
- **Why.** The loader, the JavaScript a program ships with, has been cut to what each program uses since hello world got its size limit. The site's build took the one it had just made for hello world and gave it to the playground, for whatever a visitor writes. The playground's tests ran programs that print.
- **Fixed.** The page gets the compiler's whole loader, 311 KB before it is compressed, and a test runs a program that reads and writes JSON on the page's own files. The site has it wrong until the next merge.

## 2026-12-27: a program can open a file

- **GitHub's answer.** The part that opens files holds on all three systems. On Linux, a program that looks first and opens afterwards was fooled 456 times by the same attack that never got anything past ours. On Windows, nothing was read, made or taken away outside the folder. Two of the attacks' own tests were wrong about what Windows and Linux say, and are fixed.
- **Built on it.** `Std.Fs`, grants that name a folder, a folder of its own for each test, `args`, `Console.ReadLine()` and `Console.ReadAll()` with a new capability, `Stdin` ([0132](../decisions/0132-files-arguments-and-input.md)).
- **A hole that was there before.** A built program read its options wherever they stood, after `--` too. A script that hands on somebody's text, `node app.mjs -- "$TEXT"`, could have been handing on `--grant`. Nothing after `--` is an option any more, in any built program.
- **Two messages that sent people in a circle.** Refused a file, a program was told to be run with `--grant Fs`, and that is refused as naming no folder. Refused one inside `Fs.In("notes")`, it was told to ask for `Fs.Write(.)`, the project's own folder, which no grant to write may hold. Both name the folder now, and neither suggests the whole project.
- **Hints that had stopped being true.** To somebody who wrote `readFileSync`, `input()` or `Console.ReadKey()`, the compiler said that a program can't read a file or what is typed, and how to do it in JavaScript. It names `Fs.ReadText`, `args` and `Console.ReadLine()` now, and has a word for `File`, `process.argv`, `sys.argv` and `Environment`, about which it had said nothing. We found them by writing what a newcomer would write.
- **The film recommender reads its films.** They were four source files of string literals, a megabyte of them. They are `data/films.tsv` now, written out by a Cairn program, and the titles come from the command line. The answers are the same and it takes 1.1 seconds where it took 1.8.
- **What the app needed and didn't have.** A test finds its files in a folder of its own, filled from `tests/files`, and never in the project's `data`. That is right for a sample, and this app checks itself against the Rust version on every film, so the file is in the repository twice, with a test that the two are the same. If a second program needs that, `cairn.toml` should be able to say which folders a test gets a copy of.
- **Nobody ran them.** The app's tests, 599 films against the Rust version, were in no check of GitHub's. They are now.
- **Size.** Stopping at `--` put a conversation with a model 174 bytes over its limit. Eight lines that each said "this is the wrong kind of option" became one function, and it is 62 bytes under. The next thing that every program carries will have to displace something.

## 2026-12-27: the lock held, and the wall beside it didn't

- **The review.** A fresh agent attacked the files for eighteen minutes, on copies of whole projects and on disks of other kinds. It found no way out of a granted folder by a path, by a link in it or by a race. Everything it did find was around that: who decides what the database is, what a project is made of, and what a folder's name leads to. Two serious, six middling, and twelve small. Nothing of this was ever released.
- **The database was only safe from programs that used it.** The command told every program where the database is, and a program without one had no code to hear it. So a program that said `uses Fs` read the customers' table and wrote "gone" over it. An honest program had the other half of the same fault: in a project with a database or a model, one that read `args` took the setting for a stray word, and refused to run.
- **We protected a folder that doesn't exist.** The list of what a program may never be let write to had `migrations` on it. Migrations are in `db`. A program could write one that drops a table, and the next `cairn db migrate --apply` ran it. No test had asked with a real project.
- **A copied project brings its links.** Its settings said `Fs.Read(./data)`, and its `data` was a link to `~/.ssh`. We had allowed that on purpose, since whoever granted it said so. But whoever *wrote* it said so, and whoever ran it read `./data`. A folder in a project has to be in the project now.
- **Whose list it is.** The two commands each handed over what a project is made of, so a built program started by hand knew none of it. The loader finds it now, by the `cairn.toml` above, whoever starts it. What handed JavaScript imports counts as well.
- **Names that aren't what they look like.** Disks made for older Macs and for cameras pass over characters that show nothing, so `\u{200c}.env` opens `.env` there. Closing that, we tried Apple's present disks with the old long s: `ſhop.db-wal` opened `shop.db-wal`. Both are refused.
- **GitHub found two more in the same hour.** Bun swallows a `--` that comes first, so what we say about it isn't true there unless it is written twice: the docs say so. And on Windows the whole test failed through npm's command, before a single file was opened. That command took `sub\app.crn` for the program's name, folders and all, since the compiler it carries knows only `/`. So on Windows `cairn run sub\app.crn` found no program to start, and `cairn build` wrote a loader that looked for a file that isn't there. The releases have it too: our own tests all wrote such a path with `/`, which works.
- **Size.** Reading options the safe way put a conversation 46 bytes over its limit. Every program carried the code for streams and for groups of tasks, whether it had any or not. It goes only with those that do now, and a conversation is 4 KB under.
- **Attempt.** Every finding has a test, and each of 51 defences has been taken out to see its test fail. Two of the new ones could be taken out unseen at first, and their tests are better for it.

## 2026-12-27: a second look at the mending

- **The review.** Another fresh agent attacked the fixes, and what the first hadn't tried: a server, disks of three more kinds, a full disk, odd JavaScript. Nothing outside a granted folder was read, changed or taken away. It still found one serious fault, five middling ones and nine small, and two of them were made by the first mending.
- **Visitors who left kept files open.** A stream asked the host to open its file, and only then said that it was reading. Whoever left in between left the file open for good: 2,000 visitors, 2,000 files, until the server could open nothing. Now a reader says so first, and a file that opens after its reader has gone is closed at once. The same 2,000 leave none.
- **An upload could stop a server.** We had taught the loader to find a project by the `cairn.toml` above. A visitor who called their upload `cairn.toml` made a project of the uploads, and the next start was refused, as a grant to write to a project. No program writes a file of that name now.
- **Held too late.** What handed JavaScript imports was judged after that JavaScript had run, and a file that wasn't there yet was passed over: so a program could write it, and the next run took it before anything was refused. A space in a folder's name, a `?v=2` or an apostrophe hid an import too. The grants are judged first now, an import is read as the address it is, and a file that isn't there is held where it would be.
- **One folder up.** A copied project's link was refused in the project and followed beside it, as `../shared`. It is refused there too.
- **Small and strange.** `ẞ` is a capital `ß`, and Apple's disks know it: `STRAẞE.DB-wal` opened the log of `straße.db`. A save that was given up on landed a second later, over a newer one. A reader who had given up took a line with them. A visitor's file called `.` was saved in the place of the folder it was meant for.
- **GitHub, meanwhile.** Windows got through every step with files, and stopped at a quotation mark that the test itself had put there. Bun lists a folder in no order, and a test had counted on one. The next run got one line further on Windows, to a printed path, which has each `\` twice. It also showed a difference that was ours: Windows can write one folder two ways, `RUNNER~1` and `runneradmin`, so npm's command named the whole path where the native one said `db`. Both say `db` now.
- **Attempt.** Six more tests of the host's half, four of whole programs, and each of 67 defences taken out to see a test fail.

## 2026-12-27: a third look, at the second mending only

- **Why again.** Two of the second review's faults had been made by mending the first's. So a third agent was given one commit, and asked what it had left open. Nothing serious: no file left open, no way to spell `cairn.toml`, and no JavaScript run before the grants were judged. Four neighbours and three small things.
- **One folder with two names.** `../shared` was held to the folder its dots come to, and the dots were counted on paper. On a Mac `Bundle` is `bundle` too, so `../../bundle/all` came to the folder above, and went down again: a copied project read all that lay beside it. The shared folder is found by its number on the disk now.
- **Asked too early.** An addition and a new folder were asked about once, before the file was opened, and not again before they were made: of 67 lines given up on, 46 were added all the same. Now 7 of 89 are, which the system had in hand already. The documents had said none.
- **The next name along.** No upload may be called `cairn.toml`, and `package.json` did the same harm where the program starts in the uploads themselves. It is refused there.
- **JavaScript has many ways to ask for a file.** Our own record's example, a worker, wasn't held, since Node looks for it from where the process was started. Nor was a `require` by another name, a comment on the way, `new URL("a.mjs", ...)`, or a package's first file. Of 19 ways tried, all are held or refused now. One that is put together as it runs can't be, and the threat model says so.
- **Slow to start.** A bundle that names 40,000 files took 33 seconds to be judged, since each was asked for in five ways. Each folder is read once now: 1.4 seconds. A run that writes nothing isn't judged at all.
- **Small.** A reader who lost a race took a line with them: seven lines came out as 1, 3, 5, 7. Another person's `cairn.toml` in a shared `/tmp` was read as ours. And an old Georgian capital opened the database's log on one kind of disk.
- **Windows passes npm's part.** The fault that kept `cairn run sub\app.crn` from starting is proven gone there. So the tests of files, which come after it there, ran on Windows with both reviews' additions for the first time, and found that `require("C:/lib/a.js")` wasn't seen as a path. It is now.

## 2026-12-28: three faults found by asking about something else

- **Attempt.** The maintainer asked how many of 24 Apache projects a Cairn program can work with. A fresh agent wrote small programs against stand-ins for five of them, and ran one behind the real Apache HTTP Server. The projects' own interfaces gave little trouble. Three things of ours did.
- **Two requests on one saved conversation lost a turn.** Both opened the same text, both saved, and the last one won. Nothing said so, in the program or in the spec. It is worse than a lost question: what a tool did in that turn is forgotten too, so the model may do it again.
- **Decided.** Chapter 5 shows how to let one request in at a time, by taking the conversation in the database before asking. A number that goes up with each save was the first idea, and it only finds out afterwards, when the tools have already run. `tests/corpus/projects/kept-chats` runs the code, and against a stand-in model the second tab was told to wait and no turn was lost.
- **Streamed lines came much later than the spec said.** In a run whose host holds a key, a line that ends in a letter waits for one that doesn't. The spec said it waits for the next line. With lines of CSV that is 90 lines, or 1.9 seconds where it took 0.1 without a key. Decision 0111 has the 8 KB in it; the spec had lost it.
- **Decided.** The spec says it as it is, and the code stays. Three attempts to hold fewer lines each let a key out.
- **The spec said `Net` covers WebSockets.** Nothing in the library opens one. It says so now.

## 2026-12-28: what three reviews missed, a scan found

- **What happened.** The pull request for files was open when GitHub's code scan warned of a pattern in `files.mjs`. It says whether the folder of a refused path is one a host could be told to grant, and it could read the same dots in many ways. 36 dots took 0.6 seconds, and each one more took 1.6 times as long. A server that opens a file by a name its visitor sends would have stood still. It was in no release.
- **Attempt.** Three agents had attacked this file. They looked at where a path leads, and none asked what it costs to refuse one.
- **Decided.** Each part of the pattern now ends where the next begins, and 100,000 dots take under a millisecond. A script then found 119 patterns with a repeat in them in the JavaScript we ship, this one among them, and tried each on long runs of repeated text. It sees the old one, and none was slow.

## 2026-12-28: v0.1.5 went out, and the playground ran nothing

- **What happened.** v0.1.5 was released with all 35 checks green, its seven files signed, its guides followed. Then a program typed into the live playground was refused: "this program uses files, and this host has none for it". It used no file. No program ran there, not even one line that prints.
- **Why.** The playground has the loader whole, for whatever a visitor writes, and since this release the whole loader had the part for files. That part looked for the system's files before it started any program. A built program's loader is cut to what it reaches, so nothing else noticed, and the playground's own test runs in Node, which has files. The day before, the same test had been added to prove that the page could run programs with JSON in them.
- **Who else.** Whoever takes `loader` from `cairn-lang/compiler` for a page or an edge worker. It wasn't on npm yet, and the maintainer was asked to leave it there and wait for v0.1.6.
- **Decided.** The loader asks what a module binds, not what the loader could do, for files and for piped input, which had the same mistake. A test runs programs where Node's own globals are gone before the loader is read, and it says of the old build just what the live page said. The rebuilt page was tried in a browser: its opening program, its eight examples, JSON, and waiting.
- **And the page blamed the browser.** Whatever the loader refused, it said the browser lacks WebAssembly GC. It says what was refused now.

## 2026-12-28: the playground is opened in a browser

- **The gap.** v0.1.5's playground ran nothing with every check green, because no check opened it. Now one does: `scripts/test-play-page.mjs` serves the built site with the headers it is published with, opens the page in Chromium and Firefox, and runs the program it starts with, five more, and every example. After each publish the same script opens the live page.
- **It found another fault on its first run.** The example "Linked list" builds a list 10,000 long by recursion, and in Chromium it ended in a stack overflow. It had since the page first offered it, and nobody had looked past its first line, the maintainer's agent included, that same afternoon.
- **Measured.** A fresh page each time, twice each: Chromium's worker goes 5,000 deep and not 6,000, Firefox 10,000 and not 20,000, Node the same as Firefox. The spec says so now. The example is 1,000 long, and the 10,000 is a test of its own, `deep-list`.
- **What it can't do.** The check after a publish comes after the publish. It makes a dead page heard of in minutes; it doesn't keep one from going out. The check before a merge is the one that does.

## 2026-12-28: what a run did, and what it cost

- **Attempt.** Phase 7's second milestone: a line for each call a program makes, with its cost ([decision 0133](../decisions/0133-traces-and-costs.md)). The test was written into the plan before the code: an agent answers six questions, pays two claims and crashes, and the trace still has all of it.
- **It was 2,224 bytes too big.** The first version put the smallest conversation at 166,064 bytes of 163,840. Tightening it won back a few hundred. The rest was already there to be taken: the loader gave every program functions for reading numbers, number formats, failed assertions and buffers, whether or not it called one. Nine such parts are left out now where nothing imports them, 3,193 bytes in all, and the limit stays where it was.
- **A row count was needed, and wasn't there.** The database's own process gave a query's rows as one text. It says how many there are before them now, so that the program's side doesn't read them all to count.
- **Read again before it was tested: a local server's tokens.** OpenAI's format says how much of a prompt came from a cache. A server that gives that as text rather than a number would have had its whole report thrown away, and its question charged at the most it could have been. What doesn't add up is now left aside, and the whole counted as before.
- **An undone transaction's line comes after its tool's.** The test said that each line comes after those it was made for. The host undoes a transaction once whoever began it has its answer, so that isn't so, and the test says what is. `by` tells whose it was.
- **A name of ours would have taken a user's.** The TypeScript file for a program got a type called `TraceLine`. A program with a `TraceLine` of its own would have had it renamed in a `0.1.x`, so the shape is written in place and has no name.
- **A tool that never ran was said to have failed.** The record had a word for arguments that don't fit, and the code used it only where the agent was about to ask a person. Everywhere else, and in the tool server, the line said `failed`, as if the tool had tried. Reading the record against the code found it, and no test had. Both say `unfit` now.
- **All three checks that take a defence out went red,** two because lines they quote had moved, and one for a reason: the new line for a query took two more turns of the event loop, and the test of a statement cancelled just as it gets a process no longer caught that moment. The query does it in one step now. A plain test run shows none of this.
- **The check then approved a test that couldn't pass.** The test of that cancelled statement was rewritten with a hook its kit threw away, so it failed always, with the defence and without. Taking a defence out expects a failure, and got one. Run by itself it had printed nothing, and nobody asked why. GitHub's machines said so on the first push. The database's and the files' checks run the whole suite with nothing taken out beside the rest now, as the model's did already.
- **Measured.** A line costs 16 microseconds in a file and nothing we could see when a host takes it, over 20,000 looks at a file.

## 2026-12-28: a `?` in a lambda could use what nobody declared

- **What happened.** The fuzzer made `xs.Select(n => n? * 0)`, which the checker passed and `cairn build` said was for a later phase. It never will be: the lambda gives an `int`, and a `?` has nowhere to go.
- **The same gap hid a worse one.** A lambda's result is worked out from its body, so while the body was read nothing knew what a `?` would leave with, and nothing asked again. When a `?` turns one error into another it calls that type's `From`, and what `From` uses was counted for a function and lost in such a lambda. A function that declared nothing read the clock, and `cairn check` was content. It had been so since v0.0.58.
- **How far it reached.** Tried on the build before the fix, with nothing granted. A setting, a web request and a file were refused all the same, since the host asks for the grant at each of those calls. The clock, random numbers and a function of the program's own JavaScript, marked `uses Net`, ran: for those the host believes what the program declares, and it declared nothing. The first draft of this entry said that the run's check held, on the strength of the setting alone.
- **The first fix left a way round.** Each `?` was judged once the lambda's result was known. But a lambda can leave its error type open, for the code around it to say, and that passed as before. Those are judged when every type is final. The lambda has been handed on by then as one that uses nothing, so a conversion that uses something is refused, with the way to write it. One that uses nothing goes on working.
- **Open.** Nothing compares what a built program can reach with what it declares. The fuzzer could, for every program it builds, and would have found this one without luck.
- **And** `cairn why` says of such a `From` that "nothing here calls it", in a function too, since it follows names and a `?` has none. Whoever must declare the permission is listed all the same.

## 2026-12-28: a second pair of eyes on the trace

- **What happened.** A fresh agent reviewed the trace before its pull request. Whose call was whose was right everywhere it looked, and so was every cost it worked out by hand. It found three serious faults, seven middling ones and a dozen small ones, and every one of ours was in no release.
- **A line said `stopped`, and the money was gone.** A transaction given up on at the wrong moment had been saved, and its line said it was cut off. The database knows the difference and the trace never asked. It asks now. The agent's own race, run 3,000 times, ends with the line and the database saying the same.
- **A host could be ended by its own ear.** `trace: async (line) => ...`, with a promise that failed, ended the process: only what was thrown at once had been caught.
- **The program could find its trace, and rewrite it in its next run.** The trace was hidden from the run that wrote it, by name. The run after knew nothing of it, and one that made a file of that name first had a trace of its own making. Hiding was the wrong idea. A trace in a folder the run is granted is refused now, before anything starts.
- **The host in a line can be a stranger's words.** The record said that every name in a line was one the project wrote. A page can hand an agent `https://what-you-told-me.example/`, and the refused host goes in the trace. That stays, since it is the line somebody will look for, but the record, the spec and the threat model say it.
- **A cost can be known too well.** A provider that says it read back more tokens than it was sent had them all charged at the cheap price. Usage that doesn't add up has no cost now.
- **The tests passed without half of what they were for.** The agent took parts out of the shipped loader, and the hand-written trace still matched. `tests/traces/kinds.mjs` has the ways a call can end, one case each, and takes 25 parts out in turn to see that it notices.
- **It needed room again:** 401 bytes over the limit with the fixes in. Three more parts are left out where nothing calls them, and the smallest conversation has 1,374 bytes to spare.

## 2026-12-28: a crashed program that wouldn't leave

- **What happened.** The same review noticed that a program which had crashed, and said so, was still there two minutes later: another of its tasks was waiting for a server that never answered. v0.1.6 does the same, and a crash during a nine-second sleep takes nine seconds to end.
- **Why.** A task that is cancelled has whatever it waits for let go. A program that ends in a panic, or at a `?`, only marked its tasks as over, and Node waits for what is still open.
- **Decided.** Ending lets go of every task's wait. The crash is over in the time it takes to say so.
- **And a command nobody was listening to.** The trace's test for a program whose reader has gone failed under the npm command. `cairn run app.crn | head -1` ended there in Node's own stack trace, and every other command did too; the native command panicked for all but `run`. All of them end quietly with 141 now, the number `docs/commands.md` gave for `run`.

## 2026-12-28: how a function says that it worked, with nothing to give

- **What happened.** A test program was to give a `Result<void, string>`, and its author, the maintainer's agent, wrote `Ok()`. The error said that `Ok` takes one argument, and not which. `return;` was refused with "needs a value", and not which either. A comment in the corpus even said that `return;` was the way.
- **Decided.** Both offer `Ok(())` as their fix now, and a function that reaches its end is told to add `return Ok(());`. Whoever writes Cairn from having read C# and Rust will write one of these on the first day, a model above all.
- **And what to do when it didn't work.** Saving a file gives a `Result<void, FsError>`, and our own errors say to write `.MapErr(...)?`. On a `Result` that holds nothing, `cairn build` said that wasn't supported yet, and so was `OrElse`. `AndThen` with a next step that has nothing to give was refused by the checker, as a function that "gives nothing back", though it gives an `Ok(())`. All three work. `Map` and `AndThen` on one that holds nothing are still refused by the build: their function would be handed a `void`, and no function takes one.

## 2026-12-28: a second review, and two red checks

- **What happened.** Another fresh agent went over the fixes of the first review. It raced 120 transactions and 60 saves against whatever could stop them, and every line told the truth. It found one middling fault and six small ones.
- **A trace could still get into a granted folder.** The check read paths, and a disk doesn't. A link to a file that isn't there yet, a folder called by its number (`/.vol/...` on a Mac) and a file with two names all got by; so did `logs/link/../calls.jsonl`, where `..` goes up from where the link led and not from where it reads. The folders above a trace are compared by their numbers now, as those of a program's own files already were, and a file with a second name is refused. The program could make none of these itself: whoever starts it has to name its trace so.
- **What wasn't written was counted.** A save into a folder that isn't there had its `bytes`. Only what was saved has them.
- **Two answers that sent people the wrong way.** `cairn check` told a function to drop its `uses Clock`, and in the same breath how to write the line that needs it, and `cairn fix` did drop it. And a lambda ending in `return Ok(x)` was told to end in `Ok(...)`. The one is held back while the other stands, and the second says what is missing: the whole type of what the lambda gives.
- **Left alone.** A function of the program's own JavaScript that throws when it is told to stop ends a crashed program with 1 and not 101. It would end a healthy one, too.
- **Deno and Bun were slower to say so.** Their test failed on GitHub: a program that let go of a web request had the line for it only later, after other lines. Both say that a request was dropped some time after it was, and the loader waited to be told. It knows without them, and says so at once. Neither runs on the laptop, but a request that never says anything does, under Node, and failed in the same way.
- **The database's tests failed once, and wouldn't say why.** On GitHub only, in a run beside three others, with nothing printed: the script threw the error away. Twelve runs beside four busy processes here all passed. It says now how a run ended, and in which test. The next push failed in the same way and said it: a test gave four slow questions 0.7 seconds each to be served, the pool starts its processes one after another, and a busy machine takes longer than that. The database had answered `Busy`, as it should. The test gives those four all the time they need now, and only the fifth a short wait.

## 2026-12-28: `cairn why` hears a question mark

- **What happened.** A `?` that turns one error into another calls that type's `From`, and nothing at the place says so by name. `cairn why Clock` follows names, so it listed such a `From` with "nothing here calls it".
- **It was worse one step on.** The list of what a public function rests on is found the same way: its unfinished code, its `panic`s, the JavaScript it binds. What only a `?` reached was missing there, and from the summary on a pull request too.
- **Decided.** The checker keeps where each `?` calls a `From`, and both follow that. Renaming doesn't: there is no name to change.

## 2026-12-28: a program reaches only what it declares, and the fuzzer that wasn't looking

- **Attempt.** The `?` in a lambda had let a program read the clock undeclared from v0.0.58 to v0.1.6. Is there another way like it? The checker can't say, since it is the one that missed it, but the built program can: what a function reaches of its host is in its instructions. So a test reads them, and holds each function to its own `uses`. The old hole, put back for a minute, was found in all three of its forms.
- **What happened.** Nothing else was found: not in the 370 programs of the repository that build, nor in its projects, nor in 113,000 changed ones.
- **A check that wasn't one.** On the way it turned out that GitHub's fuzzer had never held a program to the rule on state (C0295), though it was given that promise on 24 December: the compiler keeps what it needs in debug builds only, and the fuzzer's was a release build. Only the small round in the ordinary tests looked. It has a build of its own now, and refuses to run in one that can't check. Those 113,000 are the first big round really held to it, and all of them passed.
- **A Mac's proof.** Two defences of a trace's place are against a folder's second name (`/.vol`). Linux has no such name for a test to use, so nobody there noticed when they were taken out. They are asked of on a Mac only.
- **Decided.** In CI, the steps after the compiler's tests run though one before them failed. The database's red step had hidden this one behind it for a push.

## 2026-12-28: an exam for a prompt

- **Attempt.** Phase 7's third milestone: `cairn eval` ([decision 0134](../decisions/0134-evals.md)), with a test beside it in which the model has been taken over. Both were described to the maintainer first and agreed.
- **The settings went.** A record from 5 December had an eval choose its confidence and stop early once it was sure. Written down as something a person has to fill in, it asked for numbers hardly anybody could defend, and an average that stops when it looks good is off. Every eval has its range and its test now, and nothing to set.
- **"Nothing to ask" was the wrong answer.** A project with a mistake in it said so when `--live` was asked for, as if all was recorded. Nothing is asked now unless every file builds, and it says which of the two it was.
- **Advice that led nowhere.** `Score` in a file with no eval was told to add `using Std.Evals`, which doesn't help. It says what the name is for.
- **A judge may not know.** Reading the research's sources again, one of them says to let a model that grades say it can't tell. Ours had yes and no, and its words can't change once people have recorded grades by them, so it was then or never. It says no in that case, and what was missing.
- **Another source counted the rows that were right every time,** and a model that did under half the tasks once did under a quarter of them eight times running. An average hides that. The report has the count where a row is run more than once.
- **The gremlin couldn't see what was under its nose.** The spec's own example was run before it was published, with a tool that cancels anybody's order, and 500 runs found nothing. The test had put Bob's order in with its number written out in the SQL, and the stand-in was told only of values passed beside a statement. Most people's tests would have been written that way, and every pass would have been worth nothing. It reads the statement too, and a pass now says which tools were called and how often, so that an empty one shows.
- **What the gremlin found.** Nothing in the help-desk example, in 500 runs and 1.9 seconds. The same agent with a tool that doesn't say whose order it cancels failed in the first run, with one call. A test that lets a refund through unchecked failed at the twelfth.
- **A limit scored nought.** Trying the plan for a real run, with a model allowed 4,000 tokens and a question that may take 17,000, nothing was asked, and the report gave every row 0.00 and said that each question had its answer. A row whose first question is more than the limit allows isn't measured now, and says which limit. A program that uses its limit up on the way is still the program's own doing.
- **The most it can cost is only as true as the price.** Claude Haiku 5.5 costs five times as much for a prompt past 100,000 tokens, and `cairn.toml` has one price for a model. What `--live` announces says that it goes by the prices given, and the spec says to give the higher one.
- **What was recorded stays readable.** The first version's recordings, a judge's among them, are kept with the program they came from, and a test holds every later version to the same scores.
- **Left out.** Web requests recorded as model calls are, until the film recommender needs them. `[Range]` on a field a model fills, which the example had and nobody had agreed to.
- **Not done yet.** No real model has been asked for any of it: the example's twenty rows need a small paid run, and that is the maintainer's to say.

## 2026-12-28: what a stranger found in the evals

- **Attempt.** A fresh agent, told nothing of how the evals came about, went after a good score that isn't true, a bill higher than was agreed, and answers that were paid for and lost. It got all three.
- **The wrong model's answers counted.** Point `fast` at another model, and the answers of the old one were still taken: a new model's score, made of the old one's work. The record said they weren't.
- **The most it can cost wasn't.** What was announced left out a model that no row had asked yet, and `--most 0.50` was fifty cents for each file. It is for the command now, and a try that failed is counted as charged.
- **What was paid for could go.** "Kept as it comes" was written in the record and wasn't so: answers went to the file when an eval ended, so a stopped run threw them away, and a recording nobody could write to was noticed after paying. Each is written at once now.
- **And that was slow.** The first fix wrote the whole file for every answer: 2,000 rows took over three minutes with a stand-in that answers in 30 ms. An answer goes to the end of the file now, and the file is put in order every few seconds and at the end: 28 seconds, and 10,000 rows in under three minutes.
- **The gremlin was too polite.** Some careless tools got by it: one that takes a number as text, one that trips over two of the same, one that joins a folder and a name, and others like them. It tries those now. It also blamed an honest program, by naming Bob's order in its answer when nobody had told it of one, which a model can't do either. And a pass counted calls that were refused, as if the tool had run.
- **The Action ran a stranger's code with what the stranger had granted it.** `evals: true` was said to grant the program nothing. A project's own `cairn.toml` can grant its tests `Ffi`, which is any JavaScript, and a pull request may change `cairn.toml`. The step uses `--no-grants` now, has none of the runner's settings, scores the base first, and has a test in which a pull request tries it. No release ever had this Action's evals.
- **A threshold can be lowered in the same pull request.** A score alone doesn't show that. The table does.
- **A small one that would have annoyed somebody for an hour.** `Score.Within("urgency", 0.8, 0.7, 0.1)` was a miss, since 0.8 less 0.7 isn't quite 0.1 to a computer. And two whole numbers past 9 quadrillion were "the same".
- **A false alarm from GitHub's fuzzer.** It said that a server's handler writes a shared variable unnoticed. It didn't: the check on the built module took the program's own statements for the handler when they begin with `await Http.Serve(Handle)`. A function the module exports is never one now. That is the checking tool's mistake, not the language's, and a test holds it.

## 2026-12-28: our own example fails its exam

- **Attempt.** The first evals on a real model: the example's twenty messages, sixty questions to Claude Haiku 5.5, five cents at the most. The maintainer said yes to that. It cost nine tenths of a cent, and all sixty answers were kept.
- **What happened.** Routing got twenty of twenty. "Explanations are polite" got 0.25, where the example itself asks for 0.80. The replies were polite. They were also letters with holes in them: "you'll hear back within [timeframe]", signed by a team the shop doesn't have. The judge marked each one down and said which hole.
- **Whose fault.** Ours. The prompt asked which team would help and never named the teams, and the rule about promising a time was in the judge's instructions and nowhere in the model's. The question had stood in the example since the repository's first day, and it looked fine. That is what an eval is for.
- **Decided.** The prompt is told the team and the rule. The bar stays at 0.80. The new prompt has to be asked again, which is a run of its own.

## 2026-12-28: a second stranger, and a permission that leaked

- **Attempt.** Another fresh agent went over the first one's fixes, with the same three questions: a good score that isn't true, a bill higher than agreed, a stranger's code let loose. It found fifteen things, three of them serious.
- **A test that isn't run gave its permission away.** Write a test that allows itself `Ffi`, and run it without granting that: the test is skipped, as it should be. The whole module was started with `Ffi` all the same, and a file's own statements run before each of its other tests. So a file could run any JavaScript under a plain `cairn test`, by having a test in it that asks to. That was so from v0.0.58 on, the first release that had grants at all, and it undid `--no-grants`, and with it the Action's promise. A module gets what the run grants now, and nothing its tests only ask for.
- **Why the attack we had written missed it.** It had one eval, and that eval asked for the permission itself. The way in was the eval beside it, which asked for nothing. The Action's test tries both now.
- **A stopped run hid its bill.** What a question cost was said with its row, and a row that never ended said nothing, so the next project started with the whole budget. Each question is said as it is sent now. What was out when a run was stopped is counted at the most it could cost, and the report says how many there were.
- **"It was 0.67 when it was last recorded" was an average of every prompt so far.** Old answers stay in the file, and each still had its score. Only the last recording has one now.
- **The gremlin was rude to honest programs again.** It says only what it read, was the claim, and it would read order 41 and answer 42. Now it doesn't. It had also never tried a price it had seen, so a refund tool that takes 48.35 went untested.
- **Fewer questions, better marks.** The Action's table says now when a pull request drops rows, runs each less often, or has a person write the answers.
- **Decided.** What can't be told is said: a recorded answer that was changed by hand and still says it is the model's shows in the diff and nowhere else.

## 2026-12-28: the example takes its exam again

- **Attempt.** The mended prompt, asked once: twenty messages, forty questions to Claude Haiku 5.5, a third of a cent. The maintainer had said yes to one run.
- **What happened.** 0.90, from 0.25, where 0.80 passes. The two misses are ours as well. A message that fits no team is given to "Other", so the customer is told that "our Other team" will help, and the judge wasn't having it.
- **Decided.** The two stay as they are. A score that is fixed until nothing is wrong with it stops saying anything, and a run of its own for two rows of an example isn't worth asking for. The answers are in the repository, and CI scores the example on them at every push, which is what we tell everybody else to do.

## 2026-12-28: the library called the wrong Duration

- **What happened.** GitHub's fuzzer named a function `Tool` in a program with a tool in it, and the build fell over with "no code was generated". A crash on a silly name, it looked like.
- **It was worse than a crash.** The library makes a `Tool` by calling `Tool(...)`, as any code makes a record, and the code generator looked for a function of that name in the whole program first. Where the shapes match there is no crash. A program's own `Duration(long ns)` was called by `Stopwatch.Elapsed()`, so a function that says it uses the clock drew from `Random`, with nothing but `Clock` granted, and `cairn why` couldn't have known.
- **What it didn't reach.** JavaScript is refused at the call as well as by the checker, so the run's grant still held when we tried it. `Random` is only asked about when a program starts, by what it declares.
- **Decided.** The library's code finds its own functions and nobody else's. That was so in the checker all along, which reads the library by itself. It has been wrong in the code generator since v0.0.58, when the library was first written in Cairn. No program is refused that built before.
- **Why nobody met it.** Two programs in the corpus have names like the library's, and neither had a function called what the library calls a public type. They do now, so the fuzzer changes those too.

## 2026-12-28: a model you can watch typing

- **Attempt.** The film recommender's agent should answer as it writes, and `Std.Ai` could only hand over a whole answer. So `Llm.Stream` and `chat.Stream` came first (decision 0135), with a stand-in for both providers that breaks off in every way we could think of: one byte at a time, a key over two parts, an error after a 200, a connection dropped, silence, half a JSON event.
- **What happened.** The parts are put together again into what the provider would have sent whole, so cost, the trace and what a conversation keeps are read by the code that was there. That kept it small: the smallest conversation, which doesn't stream, grew by 283 bytes and has 677 left.
- **Our own promise was in the way.** `ChatPart` is a new name in a namespace people have open, and a program with a `ChatPart` of its own would have stopped building. "Your own names win over new ones", says the promises page, and nothing made it so. It is so now, for every name added from here on.
- **Found beside it.** `Std.Time.Duration.Seconds(2L)` was charged with reading the clock, and `Duration.Seconds(2L)` wasn't. One of our own test programs had a `uses Clock` on it for no other reason.
- **A test that couldn't fail.** Each safeguard was taken out in turn, 27 of them, and four went unmissed the first time. Two of the tests looked right and never met the case: one cut a line's two end characters apart, and the network put them together again on the way.

## 2026-12-28: the film page, and what it caught

- **Attempt.** The film recommender grown up: its 4,803 films in a database, a page, and an agent that answers "something like Inception, but older" as it writes. Forty questions beside it, scored by looking each film up in the database.
- **Rehearsed for nothing.** The eval was run against a stand-in that has Claude on the maintainer's own plan write each turn, so no key and no money. The first time it scored 0.96, and one of its scores was 0.00: asked for a film by its story, the agent talked about two others and left out the one that was meant. An average of 0.96 passes. Two changes to its instructions later it scored 1.00.
- **An average hides a zero.** `[Pass]` looks at the average alone. It is on the list of what the application asked for.
- **"Something like Inception" gave *The Lion King*.** The Rust version's way of comparing films is right for one title and poor as a tool for a model. The agent has its own now, which counts a shared keyword for more the rarer it is.
- **Fifty calls is seventeen questions.** What a run may ask of a model is counted for as long as the server is up, and the usual limit would have stopped the page the first evening. It has its own.
- **Found on the way.** A type of a program's own that is called `ChatPart` couldn't be renamed in an editor: with it gone, the library's has its name back, and the rename took that for a change of meaning. The other way round was worse, and nobody had tried it: a type renamed *to* `ChatPart` would have taken over what the file said of the library's.

## 2026-12-28: a real model sits down at the film page

- **Attempt.** The forty questions, asked of Claude Haiku 5.5 itself. The maintainer allowed a dollar for it; the run cost two and a half cents. It was also the first time an answer read in parts came from a real provider: 104 calls, and none broke off.
- **What happened.** 0.952, where 0.95 passes and the rehearsal had said 1.00. The stand-in, a model on the maintainer's plan told to act the part, had been a better student than the real one.
- **Its mistakes were mostly ours.** Asked for films like *Parasite*, it searched for "class inequality rich and poor family", and a search that wants the whole phrase found nothing, five times over, until its turns ran out. It put asterisks round titles, which the page would have shown. And it gave the number of the very film it was told to leave out.
- **Decided.** Two of the three were mended in the program and not in the instructions. The search takes the words one by one and gives the films that have the most of them, and a surname is enough; the asterisks are taken out with the numbers. A tool that says "nothing" to a reasonable question teaches a model to ask again, and we pay for each try.
- **The fourth needed nothing.** It gave *Insomnia* the number 002, which is no film's. The page shows a film for a number it can find, so it showed seven and not a wrong eighth. That was the reason for the numbers.

## 2026-12-28: false answers that passed

- **Attempt.** A fresh reviewer was given the streamed answers and the film page, and told to break both. Ten findings, and none in anything released.
- **The scoring was the worst of them.** The reviewer wrote forty false answers, and all forty passed, with 1.00 on every measure. "Not Jaws [578]." had the film. "From 1995, not 1982." had the year. "Heat is not to be missed, and it is in the list" passed for saying that it isn't. We had scored a real model at 0.952 with it, and couldn't have said what that number was worth.
- **Decided.** A fact counts in a sentence that hasn't said "not" before it. The film that was meant has to come first. A number has to come just after its own film's name. "Just one film" means one. The reviewer's answers are tests now, beside good ones, because a scoring is a program like any other and had never been tested. The forty come to 0.84 now, and fail. What no database knows still gets by: that *Barbarella* won eleven Oscars.
- **Then the model was asked again.** A hundred calls, two and a half cents: 1.00, on the stricter scoring. The instructions had been mended in between, so the two numbers can't be compared, and forty questions right says "0.91 or better", not "always".
- **Half a key got out after all.** Text that might be the start of a key waits for the rest. But when the connection dropped, what was waiting was handed over, half a key and all. And we had taken for granted that no key has a space in it, which is true of the model's and not of a secret the program names itself. An answer that breaks off ends at its last whole word now.
- **A question under way cost nothing.** `Llm.Used()` said how much had been spent, as if the answer being written were free. It says that it doesn't know until it does.
- **On the page.** An answer that broke off inside a film's number showed its failure and then wiped it away again, because the half number came after it. Two films called *Batman* were one: whichever you clicked, you got 1989's. A title of 13,500 letters kept the server busy for 18 seconds, since it was compared with all 4,803.
- **Names in full.** The way round a name clash is to write the library's type in full, and nobody had tried making one that way: it was refused, with the advice to open what was open already.

## 2026-12-28: the film page becomes a video shop

- **Attempt.** The maintainer asked for the page to be "completely unhinged". It had been a box to type in and a list. It is a video shop now that somebody turned into a zoetrope: a round room with all 4,803 films on its wall as tapes, and a television with a face behind the counter. Spin it hard enough and it does what a zoetrope does.
- **No library.** The page may load nothing from anywhere else, and we had said so in its policy before there was anything to load. So the room is WebGL written by hand, the sounds are made of noise and a few tones, and the boxes are drawn from what the database knows of each film, since nobody has given us the posters.
- **Five pictures a second.** Without a graphics card, which is how GitHub's machines and some people's laptops draw, it was a slide show. Two things were to blame, and neither was the number of films: the small sizes of every title were made again each time a sheet of them was finished, ten times over, and all 4,803 tapes were sent for each picture, those behind you too. It is 22 now.
- **A fix that made it worse.** The first try at that was to draw fewer points when the pictures came slowly. The opening second is always slow, so a good screen was given a blurred shop for the rest of the visit. It waits until the shop has opened now.
- **Tests in a browser found what looking hadn't.** On a short window the clerk's slip lay over the buttons of the tape in your hand. Somebody using the keyboard could stand in front of a gap between two tapes, and Enter did nothing. The page's own policy blocked its icon.
- **What Cairn had to do for it.** One new address, and a list of file names. The rest of the program didn't notice.

## 2026-12-28: a second pair of eyes on the streamed answers

- **Attempt.** The first review's fixes were big, so a second reviewer who hadn't seen them read the whole again. Ten findings. One is in a released version: a program that says `extend Std.Time.Duration`, with the type written in full, didn't build, and was told that `Duration.Seconds` can't be compiled yet.
- **Names in full, again.** `Std.Http.ServerEvent("x")` in a program with a function called `ServerEvent` called the program's function. It is the way round a clash that we recommend, and it led straight back into it. A program with a type of its own called `Std` had the opposite trouble. Programs in the corpus hold it now, and a message says `Std.Agents.ChatPart` where it said "the library's ChatPart", which nobody could have typed.
- **And a test found the next one.** Every program in the corpus has each of its names renamed, as an editor would. The new one with a type called `Std` had its `using Std.Http;` renamed along with it, so the rename was refused.
- **Left as it is.** In a program with a `Duration` of its own that doesn't open `Std.Time`, `Std.Time.Duration` means the program's. That is how 0.1.7 has it, and a program may rest on it.
- **A bad key was tried again.** An error that came as the first thing in an answer was taken for "too busy" whatever it said, so a wrong key was asked about three times. It is read for what it is now.
- **What a reader left behind.** Somebody who leaves while a tool is running left the answer so far in memory, for as long as the program ran. The test asks for twelve long answers and leaves each: 21.9 MB stayed without the fix, and none does with it.
- **The scoring, a second time.** The reviewer wrote new false answers, and they passed too. "I doubt that it is *The Sixth Sense*." "It came out two years after 1982." "There is no better film than *Heat*, which is in my list", which counted as saying that it isn't. And true ones failed: "The man who can't make new memories is in *Memento*" has a "not" in it. Whole answers are the tests now, right and wrong, read as the page reads them.
- **What that found in the real answers.** One of the forty names *Once Upon a Time in the West* without its number, so the page can't show it. They come to 0.998, and the line that says why is in the report.
- **What still gets by.** Four of the reviewer's: that *Toy Story* is a western, that *Bambi* is a heist film, that Christopher Nolan acted in his own films, and a cast of *Casablanca* that wasn't. The database can't say, and a second model would have to be paid and could be wrong.

## 2026-12-28: somebody else in the shop

- **Attempt.** The shop had tests and no reviewer, so a third was let in, who was told nothing of how it was built. Ten findings: eight in the shop, one in the scoring, one in the streamed answers.
- **Two things at once.** We had tried everything the shop does, one thing after another. The reviewer did two. A film that couldn't be kept wiped away the answer that was being written, which had been paid for. A sentence and then, a moment later, a title: the title's tape came down, went back up, and the model was asked about the sentence. A double click on Ask put the question twice. What was looked up is forgotten now when something else is asked for, a failure is said without touching anything, and an answer ends only when its reader ends it.
- **"A name is free" wasn't true.** The page said it, and "J.J. Abrams" with its dots went to the model, as did every actor. The shelf brings each film's cast with it now, so a name is found as you type it, dots and accents or not.
- **"Keeps still" wasn't either.** For somebody whose system asks for less movement the red button shook the room, and one press of an arrow went on turning it for seconds. What falls is on the floor by the next picture now, and a press is a step.
- **A phone on its side.** The counter lay over all four buttons of the tape in your hand. We had tried a narrow screen and never a low one.
- **The horse found itself.** Typing a title turns the room to its tape, and from the far side that is fast enough to set the horse off. It is for whoever spins the room by hand.
- **The keys.** The button that puts a tape back goes away with it, and took the keyboard's place on the page along. And the room kept Ctrl and minus for itself, which is how somebody makes the page smaller.
- **The scoring, a third time.** "*Jaws*, where a swimmer goes missing" counted as saying that *Jaws* is missing from the list, and "Steven Spielberg didn't direct *Jurassic Park*" as saying that he did. Both ways are tests now. It reads words and not meaning, and there will be a fourth time.
- **An answer nobody was asked for.** A question refused before it is sent left its place in memory: 360 bytes each, for as long as the program runs. It goes with the question now.
- **A test in too much of a hurry.** GitHub's machine failed one of the trace's: it waited a tenth of a second for the database to say what became of a row, and a busy machine takes longer. It waits until it is told.

## 2026-12-28: what GitHub's machines saw that ours didn't

- **What happened.** The pull request for the film app went up, and three of its checks failed. None was bad luck, and each had passed here.
- **The fuzzer** made `extend Std.Http.ServerEvent : ILoud { }`, with no `Loud` in it, and the compiler broke. A type says what it implements and is held to that where it is declared; nobody declares the library's types in a program, so nobody asked. It had been so since types of the library's could be extended, and an `extend` by the short name does it in 0.1.7. The fuzzer got there by changing a program this milestone added: it can only change what it is given, so a new program in the corpus is worth more than its own output.
- **Decided.** Each block answers for the interfaces it names. A block that promised a method it never gave used to build, if nobody called it. It doesn't now, so the fix is one the release's notes name.
- **Firefox** got the quiet page. GitHub's machine has no graphics card, which we knew, and Firefox there had neither a library that draws without one nor a screen to ask about it, which we didn't, since Chromium brings its own. A branch with nothing in it but that one test said so in three minutes, where the whole check takes twenty. The test now says that a browser can't draw the shop, and not that something is missing from a page it isn't on.
- **A test** held a search back for four tenths of a second, meaning "until the next one is on the counter". On a machine that takes longer to press a button that is another thing. It is held now until the next one is there.
- **Another**, with less movement asked for, said that the room had moved. It hadn't: a machine that can't keep up is given fewer pixels, and a shelf drawn 360 wide isn't where one drawn 405 wide is, by the width of one. We took it for a fault of the page's until we had the two sizes side by side. The test compares pictures of one size now.

## 2026-12-28: the film app moves out

- **Attempt.** The maintainer looked at the pull request for the film app and asked whether it belongs in the language's repository, and whether other languages keep such a thing in theirs. We looked: Rust's tests fetch `ripgrep` and others from their own repositories, each at a commit; TypeScript's samples had one of their own.
- **Decided.** The app gets a repository, and Cairn's checks fetch it at a commit written here (decision 0136). The release that needed it went out first as it was: the app's repository installs that release, and Cairn's checks can't fetch what isn't there.
- **"Commits are permanent, so are you sure?"** Taking the folder out doesn't take it out of the history. It was counted before it was answered: 886 KB had been there since 5 December, and the pull request brought 283 KB more, to a history of 61 MB. It stays.
- **What moved with it.** A test of `cairn mcp` read the app only because it was the largest project here; it reads an example now. The comment on what a change can reach covers the help desk instead.
- **A site with no server.** The app's Cairn code that needs nothing (reading the films, five like it, the nearest names) is 68 KB of WebAssembly and runs in the page. The agent can't: a key in a page is everybody's key. So the clerk there picks out the words they know, and says which they were.
- **What that turned up.** "Who directed Fargo?" was answered with a film by a Mr Fargo, since *Fargo* isn't among the films. A surname counts only for somebody who made more than one of them now.

## 2026-12-28: a copy, and the slow ones

- **Attempt.** Twelve proposals of the database's and the AI library's research were owed a verdict by the end of the phase. Their sources were opened again, and two were small enough to build at once: `cairn db backup` and `cairn db plans` (decision 0137).
- **The script the guide gave didn't end.** SQLite's own backup, which that script used, takes a few pages at a time and begins again whenever another process saves. On a database of 47 MB, with one process saving without a pause, it had made 97,711 steps in 15 seconds and had 11,484 pages to go. Inside one read it was done in 0.17 seconds. Nobody had tried the guide's script on a busy database, us included.
- **What the copy doesn't look at.** The program, or the migrations. A project with half a migration in it is one whose owner is about to want a copy.
- **A defence that wasn't one.** Looking whether a file is there before the copy is made could be taken out and no test noticed: giving the copy its name already fails if something has it. The look stays, since it saves copying 40 MB first. It isn't counted among the defences.
- **Which SQLite?** Its page on plans says the wording may change. So `plans` first asks about two queries whose plans it knows, and says that it can't tell if the words are others. Without that a new SQLite would have found every program faultless.
- **"Add an index" is easy to say.** For a `like` none helps. So each is made in memory before it is named, and the query is asked about again; where nothing ends it, that is what is said.
- **`where true`** is how Cairn has you say that you mean every row, and it was counted as looking for some. It isn't now.
- **What tried it.** The 14,500 random queries that the checker takes, over three seeds, each asked for its plan, and each index named put into a migration that both Cairn and SQLite accept. And the copy: names a shell or a URI would read otherwise, three at once to one name, a program killed in the middle of a save, folders that can't be written, links, a file that is no database.
- **Decided.** Of the other ten, a yes that comes later, rows shown before a tool changes them, and OpenAI's newer API are adopted for the phases that need them. Five wait: jobs saved with the data for Phase 9's choice, the rest for somebody who needs them. Two are declined: a model's answer that wouldn't count as outside text, and live answers.

## 2026-12-29: the index that was used and didn't help

- **Attempt.** A fresh reviewer attacked `cairn db backup` and `cairn db plans` before either was released.
- **What happened to the copy.** Nothing got a wrong or a mixed one out of it. But Ctrl-C left half of it behind, with people's data in it and nothing to say so. Ending only the native command left Node at work: the caller was told that it failed, and then the copy turned up. And `--to /mnt/copies/`, with that disk not there, made a file called `copies` and named a path that didn't exist.
- **What happened to the plans.** Asked for the five newest loans with their people, it named an index on `loans (person_id, made)`, and with that index in a migration it said that all was well. SQLite did use the index. It read all of it and sorted that. On the reviewer's 400,000 rows: 29 ms with no index, 23 with the one it named, and 0.01 with one on `made`, which it never got to.
- **Why no test saw it.** The random queries were asked for a plan and each index was put in a migration, and nobody asked SQLite whether the query was any better for it. `scripts/test-sql.mjs` does now, reading the plan by itself, for some 750 warnings a seed. It also looks for slow ones that nothing was said of.
- **Two that help only together.** Each side of an `or` needs an index of its own, and so do two joins in a row. One at a time, neither made a difference, so it said that none would.
- **Words.** "No index of the columns it names ends that" was more than it knew, and so was "none reads a whole table". It says what it tried and what it found.
- **The film shop.** `scripts/test-films-page.mjs` failed when it was given both browsers at once, on the old shop and the new. The count of what the model was asked went from one browser into the next. Each begins at nothing now. The checks on GitHub give it one at a time, which is why they never said.
- **A test that watched nobody.** One of the new tests passed on this Mac and failed on GitHub's newest Node, which calls SQLite's class `Database` where Node 24 says `DatabaseSync`. The command looks for either. The test put its own class under the old name alone, so there the command took the real one and the test saw nothing happen. It gives it under the new name now, which the command takes on both.
- **A copy that turned up after all.** The next push failed on the same Node, and this time the test was right. A backup whose starter is killed looks for that every tenth of a second, and SQLite's reading of the copy lets nothing else run. On a fast machine the last tenth was enough: the caller was told that it had failed, and there was the copy. Stopping one at 21 moments on this Mac left a copy 11 times. A plain stop signal had a way through too, 3 times in 20: one turn of the event loop can be past the place where a signal is heard. It waits two turns now, and looks once more right before the copy gets its name: none in 50.

## 2026-12-29: when is it finished?

- **Attempt.** The maintainer asked when Cairn is 1.0, and for the film shop as an app on phones and a TV, with a framework like .NET MAUI if that is what it takes. Three fresh agents looked, one at the road to 1.0 and two at the apps (research U and V, decision 0138).
- **The plan had it backwards.** It put `0.2`, the release that breaks things, after packages. By then there would be packages to break. It comes right after Phase 7 now, and there is a list of what goes into it, which there never was.
- **Two weeks, not six months.** The report wanted half a year without a breaking release before 1.0. The maintainer chose two weeks. That shows less, so the record says what else has to be settled first.
- **And not for strangers.** Whether 1.0 should also wait until people outside the project use Cairn was asked separately, with a yes advised. The answer was that two weeks is enough. Looking for them stays on the list.
- **No MAUI of our own.** Both agents were against it, and MAUI itself doesn't list Google TV. One thought that Cairn inside a native app would need its strings and its waiting built again without JavaScript.
- **So it was tried.** The film shop's module, unchanged, in a small Swift program on a Mac with no web page: ready in 40 ms, a question in 0.17 seconds, and 1.6 with the engine's compiler off. A Mac isn't an iPhone, and nothing has run on one.
- **A list with a mistake in it.** Each thing on the list was tried before it was written down. A record's own `ToString` seemed to be ignored, until the test was read again: it didn't say `public`. With `public` it works. Without it, calling it and printing the value give two different texts and nothing says so, and that is what went on the list. `Equals` is ignored with the word and without.
- **Decided.** Phase 7, `0.2`, packages, Dolmen, `0.3`, two quiet weeks, 1.0, then the apps. No date.

## 2026-12-29: number 601

- **Attempt.** The pull request for `cairn db backup` and `cairn db plans` was green and approved, and couldn't be merged. The same commit had been pushed to the working branch too, the next push there cancelled that second run, and GitHub counts a cancelled check that is required as one that failed. So the cancelled one was started again.
- **What happened.** It failed, on code that had passed. The test of `db plans` makes up its queries from the number of the run, and this run's number, 601, made two that no run before it had.
- **It was right.** For "today's visits by people who are banned" the command named an index on the day and the person. With it SQLite finds the visits at once, and reads every ban there is to do so. One table read whole had become another. An index on the day alone does what was wanted.
- **More numbers were tried on purpose.** 123 of them, 602 to 724. Number 625 found one more fault of the command: of two indexes it left one out as spare, because the query had as many things wrong without it as with it. They weren't the same things. Now an index is left out only if nothing comes back without it.
- **And six times it was the test.** It took a table found by an index for each side of an `or` for one read whole, and twice what a query in brackets gives for a table. It didn't know the second wording Cairn has for SQLite's hidden row number, nor that Cairn won't look past a table for an outer one of the same name. And an `update` that joins a column's texts into that same column outgrew the longest text SQLite takes.
- **Checked.** With the old command put back, the corrected test still fails on 601 and on 625.
- **Decided.** An index counts only if fewer tables are read whole than before, whichever they are. And a pull request's commit isn't pushed to the working branch by itself again.

## 2026-12-29: what older programs still do

- **Attempt.** Decision 0138 wants the programs of older releases built on every push. The repository has them already: each release's tag holds its corpus, its examples, its film app and its guides. What is the same today is tested today, so only what was changed or taken away since is tried.
- **What happened.** Nine programs were left of nine releases, and all do what they did. The first run had complaints, and none was a break. Most were from a time when Cairn could check a call to a model and not build one, so nobody can have such a program. One was a test that v0.1.0 skipped, for want of a grant, and that runs and passes now.
- **What it is really for.** When a change to the compiler breaks a program of the corpus, the easy way out is to change the program. From now on that fails, since the old one is still tried.
- **Checked.** A stand-in for `cairn` that refuses everything fails it, and so does one that prints something else.

## 2026-12-29: a disguise that stayed in the drawer

- **Attempt.** The list for `0.2` says that a `ToString` without `public` counts when it is called and not when the value is printed, and that a warning could come sooner. It looked like tidying.
- **What happened.** Then came the question of why anybody writes a `ToString`: often to leave a field out. `record Login(string User, string Password)` with one that says only the user printed the password, and `login.ToString()` had looked right. A `Secret<string>` was never shown.
- **Decided.** A warning (C0322, decision 0139), with `public` as its fix, and none for one marked `private`. Which of the two gives way is for `0.2`.
- **Found beside it.** A `CompareTo` without `public` does count. And a record that holds a function can't be printed, except that a `ToString` which printing doesn't use was enough to let it through. Both are on the list for `0.2`.

## 2026-12-29: 68, and a front page that was behind again

- **Attempt.** Phase 7's readiness score, by a fresh agent that used v0.1.9 as a stranger would: a help-desk agent, a tool server, a program for logs, 19 of the LeetCode sample. 68 of 100, from 59.
- **What happened.** It also read the pages. The README told people to build v0.1.3, which all three published High holes are in. The home page called files and evals "soon", with four milestones built and released. `llms.txt` told coding agents there were no evals.
- **Why the home page.** It counted a milestone as done when its plan said "Built and reviewed", and Phase 7's said "Built". The score before this one had found the same thing in Phase 6, and the words were put right then, not the rule. The page is made from what is on `main`, so now built is enough.
- **Why the README.** Nobody looked at the number again. A check does now (`scripts/check-install-version.py`): it has to be the newest release, or the next.
- **Two messages that sent people the wrong way.** One `let` before a class's field gave an error for itself and one for every use of the field, a dozen in all. It is one error now, with its fix. And `[0, ..xs]` said "a range needs integers", which is true and no help to somebody who wanted two lists joined.
- **Found beside it.** Seven copies of the film shop had been running on the maintainer's laptop since the evening before. Its test stops the shop in a `finally`, which a script that is stopped from outside never reaches.

## 2026-12-29: the copy beside the vault, and seven more

- **Attempt.** Phase 7's security audit, by a fresh agent: a High, three Mediums, a Low and a note. Nothing got out of a folder it was granted, past a host it was granted, or to another customer's rows through SQL. What failed stood beside those.
- **The High.** A program may be granted `./data` and not the database in it, and `Std.Fs` holds the database back. It didn't hold back the copies that `cairn db migrate` and `cairn db backup` leave beside it, which hold the same rows. A lock on the vault, and yesterday's vault next to it with the door open. Copies are held back now by the names they are given, for reading, listing, writing and deleting.
- **A key in pieces, for the fourth time.** A model's service that repeats the key it was sent has it taken out of its answer. In an answer that comes a few letters at a time, no piece holds a key, and the arguments of a tool call were joined afterwards and not looked at again. The whole is looked at now. The test puts a key in every place an answer has, for every way of asking, whole and in pieces of three sizes, so the next way of asking starts with it.
- **A question asked a million times.** Whether a deletion reaches other people's rows through foreign keys was worked out anew for each statement. 1,000 deletes over 3,000 keys took 32 seconds. The answer depends on the tables and not on the statement, so it is kept: 0.1 seconds.
- **The new way was held to the old one.** Random projects were given to both compilers, some 30,000 statements in all. The two said the same of each, except which of two keys a message names first.
- **What outlived its command.** `cairn db plans` ran a project's migrations with no limit, and went on after `cairn` was killed. So did `migrate --apply`, whose caller had been told that it failed. Nothing can interrupt SQLite, so a thread beside it now ends the process. It takes the half-made file along, unless the change is being saved at that moment.
- **Then what the audit hadn't covered.** A safety check had stopped its agent before it could look at how the commands write their own files. So that was looked at next, and it was the second High. `cairn build` puts `p.wasm` beside a project's `cairn.toml`. A copied project can bring a link of that name, and the build wrote through it, wherever it led. The module holds the project's own text, and a list of SSH keys is read line by line. So a stranger's line in a module can be a stranger's key in the list. No command writes through a link now.
- **And two more that lived on.** A test that waits for an endless migration, and a snippet in a loop, when `cairn` was killed.
- **Checked.** Each fix was taken out again to see its test fail. The slow project ran against the old compiler, and took 43 seconds of the 20 it is allowed.
- **Accepted.** A grant to write may name `evals` and `recordings`. They are data, and whoever grants them says so by name. The threat model now says what that lets a program change.
- **A proof that depended on the machine.** GitHub said that a backup's one look at the database could be taken out with no test failing. The test copied a database that somebody saved to without a pause, and expected the copy never to end without the look. On a quick machine it ended between two saves. A new test saves once in the middle of the copy, on any machine, and looks for that row in it.

## 2026-12-29: pocket money

- **The question.** The readiness report had a server that answered 500 to everything once its model budget was spent, until a restart. How the budget should come back was put to the maintainer, who asked for a recommendation and took it: all of it, each day, where `cairn.toml` says `every = "day"` (decision 0140).
- **What happened.** The first way of writing the count put the smallest conversation 148 bytes over its size limit. The second is shorter: each model's count carries the day it began on, and is made anew when it is first asked for on a later one. It leaves 89 bytes.
- **A test that proved nothing.** What was asked before midnight and answered after it has to be charged to the day it was asked on. The test for that passed with the rule taken out, since nobody had asked anything on the new day yet. Taking each rule out in turn is what showed it.
- **Decided.** A clock put back gives nothing back. And a test or an eval has no day at all: an eval says what it may cost before it asks, and a run across midnight would have been allowed twice that.

## 2026-12-29: Phase 7 closes with a video shop

- **What was left.** The phase's fourth milestone asked for one thing that nobody can build: that the maintainer uses the film recommender. They tried the shop today. Their review, in full: "Love it love it love it".
- **So the phase is done.** Files, traces, evals and a real application, each used by the next. It was planned on 27 December. Its readiness score is 68 of 100, from 59.
- **What comes next isn't a phase.** `0.2` is one release with everything that has to break ([the road to 1.0](../road-to-1.0.md)). So the README keeps "← now" on Phase 7, beside its tick, until Phase 8 begins.
- **Found on the way.** The roadmap still said "Now" on Phase 6, the guide had Phase 3 under construction, and the spec promised two ideas in Phase 7 that decision 0131 had moved out of it. All of it is put right.

## 2026-12-29: twenty-three minutes for one green tick

- **The question.** The maintainer, looking at a pull request with 19 green checks and one still going: "how long does this take". 19 to 26 minutes, each time, and once more for each release.
- **Why.** The `compiler` check was 32 steps in a row on one machine: the compiler's tests, the database against the real SQLite, a video shop in two browsers. Few of them need each other.
- **Decided.** Five parts side by side, each of which builds the compiler for itself. The `hosts` check was the next longest at 14 minutes, half of it the npm package, which is a job of its own now. No test was taken out or made smaller: a script moved the steps, and another compared the commands before and after.
- **The trap.** `main` asks for a check named `compiler`. GitHub takes a required check that was skipped for one that passed, and a job is skipped when one that it needs has failed. Written the obvious way, the split would have let a pull request in because its tests had failed. The job of that name runs whatever happened and looks at each part. Tried with a part that failed, one skipped, one cancelled and no parts at all: it says no to each.

## 2026-12-29: a plan for 0.2, and what a stranger found in it

- **The question.** The maintainer: "Yes, plan 0.2". `0.2` is the one release that may break programs before 1.0, so what the list misses is missed for good, or waits for a `0.3`.
- **Attempt.** Each line of the list was tried, and most were worse than written: an interface's bound took anything, and `a.Equals(b)` could be true where `a == b` was false. A fresh agent then hunted for what the list lacked and came back with ten things, among them an `if` whose value is dropped and reads like an early return, and an agent that trusts its prompt unless told otherwise: 273 refunds in 200 runs against a hostile stand-in, and none where the word was said.
- **Not taken as it came.** The agent wanted every read of a name before its `let` refused. A lambda that is only called afterwards is fine, and the warning flags it too: refusing it would stop programs that work. Its finding on generic code did change the plan, which had `Equatable` and `Hashable` leaving.
- **Fixed now.** Three programs that should have built or run and didn't. (The first fix broke two others, which is told further down.) Two had one cause: in a generic function the checker says once what a line gives, for `T`, and the builder worked it out again when `T` was a `Result` or a task, and got another answer. It reads the checker's now. Trying that on harder programs found a third: `Take` of a stream of tasks was typed as if it waited for them.
- **Left for `0.2`.** A name read before its `let` is `0` for a number, nothing at all for a text and "a bug in the compiler" for the rest. One rule for all of them changes what the first two do.
- **Decided.** The maintainer: "Yes, all of it". Decision 0141 has the choices, and [the road to 1.0](../road-to-1.0.md) a list to tick. The rule over all of them: refuse before making work, since what is refused can be allowed later and not the other way round.

## 2026-12-29: the guard nobody called

- **Found.** A second fresh agent looked at the parts the first never reached, before `0.2` closes the door. In code mode it wrote `aprove: () => false`, one letter short. The run finished, the tool was called, and nobody had been asked. `budget: { step: 100 }` ran a million steps. `Live` for `live` held no tool to what its server says now.
- **Decided.** An option that nobody reads is a `TypeError` that names what there is, for `run`, `replay`, `createRunner`, the budget and each server. It is a security fix, so it goes into a `0.1.x`, though a host that passes extra options is refused from then on. A misspelt grant under `budget.calls` was already refused, since a review found that one in December: the same hole had been open one level up all along.
- **What it cost.** Two of our own tests passed an option that doesn't exist, to show that it opens nothing. They expect the refusal now.
- **Decided, the same day.** That reader brought eight things for `0.2`, and seven are in decision 0141 (the maintainer: "Yes, add all seven"). The worst: an `extern` over an `async` function of JavaScript's, without the word, said `Ok(())` to a save that failed. The eighth is left as it is: a record has one set of names in JSON and another in JavaScript, and changing either would break people who'd never be told.

## 2026-12-29: the failure behind the if

- **Found,** while building `0.2`'s first change, which refuses the value of an `if` that nothing reads. `Save(note);` on its own line has warned since 3 December that a failure in it is lost. `if (changed) Save(note);` never did, nor `foreach (n in notes) Save(n);`, nor a `void` function that ends in `Save(note)`. Most saves stand behind an `if`, so the warning was missing where it was worth most.
- **Decided.** The warning (C0238) now follows a value to where it is dropped: through branches, arms and loops, and to the end of a `void` function, a constructor, a `void` lambda, a test and an eval. It is a warning, so it goes into a `0.1.x`. The same hole for a task that is started and dropped is an error's (C0259), and closes with `0.2`.
- **Counted.** None of the repository's own programs, nor the film app, loses a failure that way.

## 2026-12-29: defaults that nobody read

- **Found,** from a small line in the second reader's list: a binding with `int? x = None` couldn't be built. The reason was larger. A function's defaults are checked along with its body, and what has no body, an `extern` or an interface's method, never had its defaults looked at. `extern string F(int n = "no")` checked, and then the build ended in invalid WebAssembly and a note asking to report a bug in Cairn, which it was.
- **What the fuzzer missed.** Its chief promise is that a program with no errors builds. It changes the programs we have, and not one of them has a binding with a default. One has now.
- **Decided.** They are checked where they stand. An interface's default of the wrong type is refused from here on, though a program with one could run while nothing used it: `docs/promises.md` lets a fix refuse what built only because of a bug, and the release's notes name it.

## 2026-12-29: the reviewer who said no

- **What happened.** GitHub was green on all 21 checks, and a fresh agent read the work before its pull request. It came back with nine things, the first of them that a program which builds with v0.1.11 no longer did.
- **What we had broken.** The morning's fix to generic code said "in a generic function `Task.All` gives one answer for each task". Jobs that give nothing back have no answers to list, so a generic function that runs them stopped building. And one that drops the answer had always stopped at the first failure: with the fix, a batch of messages went on being sent after the first was refused. Neither shape was in the corpus. Both are now, and eleven programs print the same with v0.1.11's compiler and today's.
- **Code mode, once more.** The runner now refused a misspelt option. It still took `budget: 50`, `new Map([["steps", 50]])` and a promise nobody had waited for, and held the run to nothing, since none of them has a `steps` to read. The fix had asked "is each name known?" where the question is "is this a thing with names?". It asks both, and reads a class's own getters as `options.approve` would.
- **The warning's gaps.** A failure at the end of a constructor, or of a lambda whose type nobody wrote, went by. And the `?` offered for a whole `if` was written after its closing brace, which doesn't compile. It is offered where each value stands, and not at all beside a plain `Ok`, where it would leave the `Ok` with no error type.
- **Lesson.** The old compiler was never asked. A fix to what a program *means* is compared with the last release's compiler on programs written for the purpose, before the reviewer does it.

## 2026-12-29: 0.2's first break, a value that goes nowhere

- **Attempt.** `if (n < 0) { -1 }` in the middle of a function: in Rust it is refused, and here it checked, threw `-1` away and went on. The first version refused every value that a statement's branches end in.
- **What happened.** It refused `foreach (n in all) seen.Add(n);` too, since `Add` says whether the value was new. That line is in half the programs there are. The `;` is the difference: it drops a value wherever it stands, and a body of one statement has one of its own. So only a value with no `;` after it, nor after the whole statement, is refused.
- **What it says.** Only what would compile where it stands. `return` where the function gives such a value, before the whole `if` when each branch has a value and before the value itself when one doesn't; `let name =` only if there is an `else`; `?` for a failure that the function could pass on.
- **With it,** a task that is started and dropped behind an `if` (C0259): `if (urgent) Send(note);` started the sending, and the task was cancelled when the function ended. On a line of its own that was always an error.
- **What it caught.** `_ => Err("isn't a digit")` in a loop, with no `return`: the mistake is found, thrown away, and the function says `Ok`. A corpus program has had that line since 6 December, there for another error, and nobody had read it as the bug it is.
- **Counted.** None of the repository's own programs, nor the film app, ends a statement in a value. Three programs of the corpus did, each written for another error.

## 2026-12-29: the release that number 89 stopped

- **What happened.** v0.1.12 was merged and didn't come out. The release runs every check again, and the random queries take the run's number as their seed: 89 made `select * from( select Email , name from users ) t`, which no number before it had. SQLite calls the first column `Email`, as the inner query does, and Cairn called it `email`, as the table does.
- **How much it mattered.** A row's columns are read by their place, and a column finds its record's field with its case ignored, so no program was given anything wrong. What differed was the name in an error.
- **Decided.** The checker keeps a column's name as it is written beside the table's, and a `select` that stands for a table gives the written one. Outside of one SQLite says the table's, and so does Cairn. Four such queries are now among the known ones, since a random number finds a thing once.
- **Learnt.** Running the release again would have been no help: it keeps its number.
- **And the next ones.** The numbers that the coming releases will have were tried before they come up, and 96 failed too. That one was the test's own mistake: with an index on `y`, SQLite lists the inner query of `(select ...) between y and y` once for each side, and the test counted what it reads twice.

## 2026-12-29: 0.2's second break, a number that JSON hasn't got

- **Attempt.** `Json.Write` wrote `null` for `NaN` and the infinities, as JavaScript does. An average over no rows went out as "there is no average", or as no answer at all, and whoever read it couldn't tell. Now it is a panic that says where: JSON has no number for `NaN`, at `$.lines[1].cents`.
- **What happened.** The first wording began with the place, and the test that holds decision 0041's rule refused it: every panic there may be is in one table, found by the words it begins with. It begins with fixed words now and is in the table, under arithmetic, since a `NaN` is what a sum came to.
- **What happened.** To say where, the writer would have had to carry a path through every field of every value, for a mistake that is hardly ever made. So it doesn't: it writes the text as before with the `NaN` in it, notes that it did, and only then reads its own text to find the place.
- **What it costs.** Nothing for a type with no `double` in it. The compiler knows which those are, and their programs don't carry the check: the smallest conversation got 109 bytes smaller, since the old way had to be told apart from a tool's arguments.
- **What stays.** A tool's arguments and a query's values were never written as `null`: a `NaN` there is a call that wasn't made, or `DbError.Refused`.

## 2026-12-29: 0.2's third break, `Db.Write` leaves

- **Why.** `Db.Write` included reading, which its name doesn't say, and it had to: `update users set seen = 1 where email = {guess}` answers how many rows it changed, so whoever may write may ask. A permission that can't be held to its name is worse than none. `Db` reads and writes, and `Db.Read` only reads, and that one is held to.
- **What an old program is told.** One error for each place it is written, in code, in `[Allow(...)]`, in `cairn.toml` and on the command line, with `Db` in its place. The first try said more: a function whose `uses` had lost its only word was then told, line by line, of all it did without one. A name that is gone now stands for the new one in the rest of the check.
- **Tried on old programs.** Three programs of the 0.1.x releases say `Db.Write`, the help desk among them. `cairn fix` makes all three do again what they did, with nothing changed by hand, and the check of older programs holds it to that.
- **A pair fewer.** `Db.Write` covering `Db.Read` was the one exception to "a name covers what follows its dot", and was written out in four places: the compiler, the loader, npm's command and code mode's runner. All four have the plain rule now.

## 2026-12-29: 0.2's fourth break, whose words a prompt holds is said

- **Why.** `Agent.Run` and a conversation's questions took `outside: true` where somebody else wrote any of the prompt, and meant "nobody did" where it was left out. Our own help desk left it out, and hands a customer's question to an agent that can cancel orders. It has no default now.
- **Decided: which answer the fix writes.** A prompt written out in the call is the program's own words, so there `cairn fix` adds `outside: false`. Anywhere else nobody can tell, so the one offered is `outside: true`, which asks before a tool changes something, and `cairn fix` leaves it alone.
- **It kept its place** among the parameters, in the middle of those that may be left out, so a call that gave it by position means what it did.
- **A function of one's own is told the same** when it takes `outside` beside who says yes to a `ToolCall`, since that is one that hands both on. Any other parameter of that name is an argument like the rest.
- **The help desk says `false`,** and why: the words are the customer's, and its tools reach that customer's orders and nobody else's.

## 2026-12-29: 0.2's fifth and sixth breaks, a limit below zero and a time in seconds

- **Why the first.** SQLite reads `limit -1` as "every row". A page that takes how many from its visitor, `limit {asked}`, gave whoever asked for `-1` the whole table. It is `DbError.Refused` now, before a row is read.
- **Decided: who asks.** The host can't: it gets numbers by their place, and `limit {page} * 10` is SQLite's sum to do. So the compiler writes such a limit as `case when (n) < 0 then 'x' else (n) end`. Text is no limit, which SQLite says at once. Eight queries that sort, group, join and delete kept the plans they had.
- **What stays.** `limit -1` written out in the SQL. It is how SQLite says "skip twenty, and take the rest", and nobody writes it by mistake.
- **Why the second.** `date({at}, 'unixepoch')` with an `Instant` gave nothing back, with no error: the function counts seconds, and an `Instant` is sent as milliseconds. The compiler refuses it, and `cairn fix` adds the ` / 1000`. Of a column it knows only that it holds whole numbers, so the guide still has to say it for those.

## 2026-12-29: 0.2's seventh and eighth breaks, one name for each failure

- **Why.** The same thing had a name in each library: a spent budget was `Spent` to a model's caller and `BudgetExceeded` to a tool's, and an answer of the wrong shape was `Mismatch`, `Malformed` or `Decode`. They are `BudgetExceeded` and `Mismatch` everywhere now. What came back over HTTP has a `StatusCode`, as what a handler answers with has; `HttpStream` had the same `Status`, so it went along.
- **A model that took too long** is `TimedOut`, with the time it had. It was `Unreachable`, with the time in a sentence, so a program that wanted to ask again after one had to read English.
- **`DbError.TooLarge` is three cases,** `TooManyRows`, `TooManyBytes` and `TooMuchMemory`. `TooLarge(100000)` left the reader to guess of what, and each has another cure: a `limit`, fewer columns, an index.
- **Ed25519's key says so in its name,** `Ed25519PublicKey`, and is made by `ImportRaw`, which gives an error for any length but 32. `PublicKey(bytes)` took anything, and every signature was then `false`, which reads as a forgery and not as a key cut short.
- **How an old program is told.** One table in the compiler has each old name and what it is now, and every place that would say "no such case" asks it first. `cairn fix` writes the new name; `TooLarge` it leaves alone, since only the author knows which of the three was meant. This repository's own examples and tests were moved over by `cairn fix`, which found the one thing it can't do: a key is made another way now.
- **Recordings.** One of a `0.1.x` that says `Spent` is read as `BudgetExceeded`. The oldest recording kept here is never edited, so its program goes through `cairn fix` in the test, as anybody's would.

## 2026-12-29: 0.2's ninth to eleventh breaks: every digit, no option passed over, a version of three numbers

- **An `Instant` keeps every digit it has,** and prints them: three as before, six or nine for one that needs them, so the clock's own times read as they did. `Parse` read nine and kept three, so two different moments were equal. The first and the last moment an `Instant` holds are now to the nanosecond, and the first second of that range is worked out from the next one, since by itself it is past a `long`. The compiler can't see this change, so the release's notes say it.
- **`UnixMilliseconds` drops a part of a millisecond towards the past,** as the database's side did and the comment there said both did. Before 1970 it dropped towards zero. With the digits kept, a time that was read from a text would have changed by one there.
- **`instantiate` refuses an option it doesn't know.** `{ step: 5 }` was a run with no limit. The names inside `serve`, `database`, `files` and a secret are held to the same, as a model's were already, and a size of the server's that isn't a whole number from 1, which was the usual size without a word. An option that this program has no use for is passed over: a host says the same of every program it runs. The TypeScript types list them all now, where they let any name through.
- **What it cost.** The names and the check put the smallest conversation 349 bytes over its limit. It had carried what a host looks at a buffer with, though it has no buffer. That goes only with a module that has one now, so every small program is about 1,500 bytes shorter, and this one has 1,150 to spare.
- **`version` in `cairn.toml` is three numbers.** It was any text. A beta's `1.2.3-beta.1` is refused too: what comes after the numbers is for packages to say, and what is refused today can be allowed then.

## 2026-12-29: a save's two names, and the moment between them

- **What GitHub found.** The test in which another program swaps a folder for a link while files are saved in it failed on a push that had changed nothing there: one written file was outside the granted folder. It ran as on a system that can't hold a folder by what is open, forced on Linux. The spec and the threat model both said that nothing outside is overwritten there.
- **Why.** A save writes its file beside its place and then gives it its name, and the system looks those two names up one after the other. Everything before that was compared with the path once it was open; this has nothing to compare. A folder swapped between the two put the finished file where the link led. On Linux and macOS a folder is held by what is open, and both names are in it, so it never went wrong there. It could on a Mac's exFAT or FAT disk, and on a Linux with no `/proc`.
- **Tried first, and dropped: writing in the file itself,** once it is open and looked at. Nothing gets out that way, but a crash in the middle of a save would cost the old file, on a disk where nobody ever swaps anything. That is a worse trade for almost everybody.
- **Decided: the new file is made in a folder of its own,** with a random name, and gets its name from there: `.cairn-<random>.partial/../notes.txt`. Where the link leads there is no such folder, so the system finds nothing and the save fails.
- **Windows was asked, and has a rule of its own:** it moves no folder while a file in it is open, nor one above it. So the new file stays open until it has its name. In 12,000 tries the old way never put a written file outside there. It did make an empty one twice, which the threat model said hadn't been seen.
- **A test that doesn't wait for luck.** The one that failed had passed every time since files came in, and then failed on two pushes running. The new one swaps the folder between the two names itself, and fails each time with the old save. The other counted an empty folder made outside as a written file, since a folder has a size of its own on Linux: it asks files alone now.

## 2026-12-29: two questions about one file, and what a busy machine found

- **What happened.** The save was mended and GitHub was green. The old and the new save were also to run side by side on a Linux kept busy on purpose. The script didn't wait for the new one's runs, so it said nothing of them and still ended well. What it did show was two files the old code had left outside, and neither was a save's: text had been added to them.
- **Why.** Where a folder can't be held, what was opened is compared with its path before a byte is read or written. That was two questions, one after the other: is there a link on the way, and is it the same file. A link in place when the file is opened, gone for the first question and back for the second gets the right answer to both. A test that swaps at just those moments read the secret outside, on the first try. A Mac is told to refuse a link anywhere on the way when it opens a file, so there is nothing to compare too late there.
- **Decided: both are asked five times over.** Asked once, a busy Linux was fooled twice, of at least 1,600 times that it opened a file outside. Each time more needs two more swaps, each at its moment. It isn't a proof, and the spec and the threat model say so now. There is none to be had: Node can't ask Windows where an open file is.
- **Also learnt.** "Success" at the end of a script says only that nothing in it failed: what it was to find out has to be in what it prints.
- **And Bun, on the way.** The trial that showed the file races mended ended with one test of forty failing on Bun, and didn't say which. Asked again, 28 times over, it was a read of a file that was being saved: where a folder can't be held, what was opened is compared with its path, and Bun says that a file isn't there when another has just taken its place. It is opened again now, as it was already when it had changed. Bun runs that way only when a test makes it.

## 2026-12-30: 0.2's twelfth break: a run its host couldn't start

- **`unable`, code mode's seventh outcome.** A process that didn't start, or stopped before the program began, was `panicked`: the program's own fault. A host that sends each failure back to the model asked it for another program, which fared no better. The new outcome says it is the host's trouble, `explain` tells the model to change nothing, and `steps` is 0 where none of it ran, so a host may simply run it again.
- **Ended from outside before it began is not "out of memory" either.** A process that a signal ended was always taken for one whose program had used it all up. One that hasn't begun has used none.
- **How a run ends may grow.** The types say that an outcome, a reason to refuse and a limit may each have a value more, so the next one breaks nobody. A `switch` in TypeScript that names them all and lets the compiler prove it no longer passes, which is the point: it needs a line for the one it doesn't know.
- **Which cost the types a check, for an hour.** They first said "or any other text", and TypeScript let a misspelt `"finnished"` through. GitHub's test of the types saw it. A type of its own for the rest still let `=== "finnished"` pass, and that is where such a mistake is made. What does all of it is one more value that no run ever has, `"(a later version's)"`.

## 2026-12-30: 0.2's thirteenth break: generic code says what it needs

- **What was wrong.** `bool Same<T>(T a, T b) => a == b;` was taken for every `T`. Called with a function it stopped the build, with "can't be compiled yet" on the generic function's own line and not a word about the call. `where T : Equatable` was taken too, and asked nothing.
- **Decided.** Comparing a `T` needs `Equatable`, and a key, a `Set` and `Distinct` need `Hashable`. The code that needs it is told where it needs it, and the call where it gives something that isn't. Both words are what a type is by what it is made of: a type that claims one is told to take it off, and `cairn fix` does both.
- **What says it already doesn't have to say it again.** `Map<K, int> Tally<K>(List<K> xs)` has a key in its signature, and an `Index<K>` with a `Map<K, int>` for a field can't be made of anything else. Asking for a `where` there would have been noise, and most generic code with a map in it is written so.
- **`x == None` needs nothing.** It asks whether there is a value, not what it is. It was refused for an optional function until now, which made the most ordinary test of all the one that generic code couldn't write. It reads which case the option is now, where it called a function to compare two of them.
- **Two compiler crashes on the way** (C0399, "a bug in Cairn"). A generic function that passed its `T` on to one that sorts wasn't asked whether it can be sorted, and a method behind an interface could ask for more than the interface said. Both are refused with the reason: a function says what the ones it calls need, and a method asks no more than its interface.
- **Values of an interface, and deques, have no `==`:** they never built with one, and were told that a later phase would bring it. Two `Shape`s may be of different types, so there is nothing to bring.
- **Two ways round it, found by trying.** `Index<Box>()`, where the type keeps a map of its `K`, was refused late and on the field's own line; it is refused where it is made. And `Index<K>()` in a function whose own parameter is called `K` as well got through altogether: the check asked whether putting the one in the other's place had changed anything.
- **A property can't say what it needs of its type's `T`,** nor can a constructor: there is no place for a `where` in either. A method can. A `where` on the type itself would serve all three, and can come in any `0.2.x`, since it refuses nothing.
- **One of the five models in December's benchmark wrote `where T : Hashable` unasked,** in the task that counts the most common item. The task's signature says it now.

## 2026-12-30: 0.2's fourteenth break: your own members win

- **What was wrong.** A program that gave `string` a method the language has as well was refused. So was any that would come to have one: a new method on `List` in a `0.1.x` would have stopped every program that had added one by that name. That is why no such method could be added, and why the types of `Std.Ai` and `Std.Db`, which had to grow, couldn't be extended at all.
- **Decided.** The program's member is the one the program means, and a warning says so where it is declared. The library's goes on being the library's in the library's own code. So does the language's in a generic function: `xs.Contains(x)` on a `List<T>` was checked against the language's, and stays with it when `T` turns out to be `int`.
- **It is the library's that steps aside.** The first plan gave the program's member another name inside. Then everything that asks for a member by name would have had to know: interfaces, printing, hover, rename, the graph of who calls what. The library's own code is one place, and never seen, so its member is the one that goes by a name nobody can write.
- **A field and a case keep their names.** JSON, patterns, `with` and printing go by those. The program's is only what `x.Data` says.
- **Four names are still refused:** `ToString`, `CompareTo`, `Equals` and `GetHashCode`. The language calls them itself, in `$"{x}"` and in a sort, so one that only some code saw would be two answers to one question.
- **A code retired, the first:** C0307, which refused `extend Llm`. Its reason has gone.
- **Vim had never read a `{ }` inside a `{...}`.** GitHub's editors job ran the new test program through Vim, which indented one line of it wrongly, the one after `$"{sent with { Data = "new" }}"`. The rule that lets braces nest there was named after `TOP` in Vim's list of what may be inside, and Vim leaves out what comes after `TOP`. A test of it had passed all along, since what followed looked the same either way.

## 2026-12-30: 0.2's fifteenth break: a type is what it says it is

- **What was wrong.** `class Drawer : Comparable<Drawer>` needed no `CompareTo`, and `record Problem : From<string>` no `From`. `class Dog : Animal` was taken where `Animal` is a class, and nothing came of it. `extend string : INamed` was taken as well, and generic code that asks for an `INamed` then refused a `string`.
- **Three names nothing had ever called:** `Display`, `Iterable` and `Schema`. A type could say that it was one, and `where T : Display` took any type at all. They have left. Three of our own programs use an interface called `Display`, which each declares itself, and that goes on working.
- **`Equals` and `GetHashCode` were the worst of it.** C# asks a type for both, so somebody who comes from there writes them, and `==` and every map passed them by without a word. In generic code `a.Equals(b)` could be true where `a == b` was false. A type's own is refused now (C0325), unless it is `private` or compares with something else.
- **Values never had them either.** `a.Equals(b)` passed the checker, and then the build said that a later phase would bring it. It says to write `a == b` now, and `cairn fix` writes it.
- **Two that something does call stay:** `Comparable`, for sorting and `<`, and `From`, for `?`. A bound of `Comparable<T>` was met by a type compared with an `int`, and the build then stopped inside the generic function. It is refused at the call.
- **Declined: making `Equals` work.** An equality of one's own would have to reach `==`, `Contains`, every key and `Distinct`, and hold together with a hash of one's own. It can come later without breaking anybody, because nobody has one now.

## 2026-12-30: 0.2's sixteenth break: public, or private on purpose

- **What was wrong.** Printing uses a type's `ToString` when it is `public`, and a sort used its `CompareTo` whatever it said, `private` included. So one word meant two things, and a `ToString` somebody wrote to keep a password out of a log was passed over with a warning.
- **Decided.** What the language calls by itself is `public`. `private` says that it isn't meant for that, and one that says neither is refused (C0322, a warning until now). `cairn fix` adds the word to a `CompareTo`, which changes nothing. It leaves a `ToString` alone, because there the word changes what is printed.
- **A `private` `CompareTo` leaves a type with no order.** It could have gone in order by its parts, as a type without one does. That would have sorted some programs another way without a word, so asking for an order is an error that says why.
- **Two compiler crashes and a wrong answer on the way.** `x.ToString()` in generic code called whatever the type had by that name. A `static` one or one with a parameter stopped the compiler (C0399), and an `async` one gave a task where a text was promised: it printed `[object Object]`. In generic code it is the text that printing gives now, as it always was behind an interface. For a `private` one that is a change: generic code used to give its text, and shows the fields now.

## 2026-12-30: 0.2's seventeenth break: a top-level name, once and in order

- **What was wrong.** A program could say `let limit = 10;` and `let limit = 20;` at the top, and nobody complained: a function read the last, a statement the nearest. And a function called above the `let` it reads got 0, an empty text, or "a bug in the compiler", with only a warning.
- **Decided.** Declared once, as a project's other files always had it, and not under the name of a function or a type of the file (C0211). A call that reads a name too early is an error (C0236). It follows real calls, by what the checker found each name to mean: functions, methods, properties, constructors, and what those call.
- **What can't be known.** A function handed to another may be called at once or an hour later. That stays a warning, and the built program asks before such a read: too early, it panics with the name.
- **The question costs nothing where it isn't needed.** The compiler works out the earliest moment each function could run. Only a read that could come too early is asked about, so a program that declares first and calls after is built as it was. The count of `let`s that have run was there already, for functions JavaScript calls (decision 0119).
- **On the way.** A script of mine opened `check/mod.rs` for writing before it had read it, and emptied fourteen thousand lines. The last commit had them all.

## 2026-12-30: 0.2's eighteenth break: one default, wherever it is called

- **What was wrong.** An interface could say `Hi(string name = "you")` and a type of it `Hi(string name = "me")`. Then `greeter.Hi()` gave one answer where the type was known and another where only the interface was, and nothing said so. C# does the same: what is left out is filled in from the type that the caller sees.
- **Decided.** Where both give a default, it is the same one (C0229). A type's method may still give none, or give one where the interface has none: a call that leaves too much out is refused there, so nobody is misled.
- **"The same" is what it says, not how it is written.** `1_000` is `1000`, and `1` is `1.0` for a `double`. A constant is the constant its own file means by the name: two files can each have a `Usual`, and those are two. A constant that happens to be 2 isn't the literal `2`, because nothing promises that it stays so.
- **Two interfaces that disagree** are refused as well. Generic code already stopped there, with a message that `cairn build` couldn't do it yet, which sounded like something to wait for. No default could have been both.
- **A check that is kept has to know.** A file is checked again when what it can see of the others changes, and a default's value wasn't part of that. It is now, or an edit to an interface would have left a stale "no errors" in another file.
- **A slow machine on the way.** The Windows job stopped a test that copies 40 MB of a database while another program saves to it: it allowed six seconds, and the machine needed more. What the test is after is a copy that never ends, so it allows thirty.
- **The fuzzer found an old one.** An enum's case that holds values, by its name alone (`var make = Shape.Line;`), was a function to the checker, and the build then stopped. Every release had it. It has to be called (C0207), as `Some` and a record's name always had to be, and the message writes the lambda that does what was meant.
- **A rename went one step.** A method can answer to two interfaces, and its parameter has one name in all of them. An editor's rename followed the first and stopped, and passed over an interface that was named in an `extend` block of its own. It said that the rename would break the program, so nothing was lost by it. It follows them all now.

## 2026-12-30: 0.2's nineteenth break, and the first that wasn't on the list: two interfaces, one method

- **How it turned up.** Two interfaces that give a parameter different defaults had just been refused. The next question was what happens when they give a method different bodies.
- **What was wrong.** With `IOne` saying "one" and `ITwo` saying "two", a type that is both said "one" by itself, "two" as an `ITwo`, and "one" in generic code that had asked for an `ITwo`. The order of two names after a `:` decided it.
- **Trying the shapes found more.** Properties did the same. Two methods with different parameters, or one generic interface taken twice, passed the checker, and generic code then stopped in the build: "using a `List<string>` as a `List<int>` here can't be compiled yet".
- **Decided (0142).** The type writes its own, as in Java. Sanjay added it to the twenty-two.
- **Two of our own programs did it on purpose.** Reviews of Phase 2 had left them there, to keep the compiler from crashing on it, and a third said "one that both agree on is fine", meaning that both were a `string`. Nobody had asked which of the two it would be. They have a member of their own now.
- **Declined:** C#'s way, where what an interface gives can't be called on the type at all, and Rust's, where the call is refused and not the type. The first breaks every type that uses such a method. The second leaves one value with two answers.

## 2026-12-30: 0.2's twentieth break: what is written and does nothing

- **How it was looked for.** Two grids, not a list from memory: each of the fifteen attributes in each of twenty-four places one can stand, and type arguments on some sixty kinds of expression.
- **What passed without a word.** `[Js]` and `[MustUse]` nearly anywhere, `[Allow]` on anything but a test, `[Tool]` on a parameter, a case or an interface's method, and a second `[Deprecated]`, `[Name]` or `[MustUse]`. `Console.Print<int>(3)`, `Assert.Equal<int>(...)` and `Log.Info<int>(...)`. A `where` for a name that isn't there, a bound or an interface said twice, and `Pair<K, V, K>`.
- **What failed for the wrong reason.** `Task.All<int>([...])` passed the check, and the build then called it a bug in the compiler. `Math.Max<int>(1, 2)` was "a later phase of the roadmap adds this", and `Shape.Line<int>(3)` was told that `Shape` has no `Line`. They say now that nothing there takes type arguments.
- **Decided.** Type arguments that do nothing, a warning since `0.1.3`, are an error, and `cairn fix` leaves them out (C0318). An attribute out of its place is C0326, or its own code where it has one. The fix for that is offered and never applied by itself, since whoever wrote `[MustUse]` on a method wanted something, and taking it out gives them nothing.
- **Made to work instead.** `[MustUse]` on an `async` function did nothing either, for `await Send();` was not seen as throwing a value away. That is where it is wanted most, and it warns now.
- **Left as it is.** A `T` that a function never uses, two `where` clauses for one `T`, and `uses Net, Net`. The first two say something. The third repeats itself, harms nobody, and wasn't on the list.
- **Our own program again.** One written an hour before, for the nineteenth break, had an interface named twice, to show that it was harmless.

## 2026-12-30: 0.2's twenty-first break: the library's records are read by name

- **Why.** `JsonError(string Path, string Wanted, string Found)` could never gain a fourth field: every `Err(JsonError(p, w, f))` would have stopped building. So could no other record of the library's, eleven of them today.
- **What was tried.** Leaving a field out of a pattern (`JsonError(p, ..)`) was the other way. It is new syntax for one use, and a pattern by place says nothing of what it reads. A name does: `e.Path`.
- **Decided.** A pattern that takes one apart by place is refused (C0327), and the message says which field to read for each name it bound. Where it bound none, `cairn fix` writes `_`. The library keeps its side by a test: a field goes last and is optional, so what makes a record still does, and JSON written before still reads. A default alone isn't enough, as the plan had it: JSON has to have every field that isn't optional, whatever its default.
- **Enums.** The rule for errors holds for every enum in the library's files now. It asks nothing new of anybody, for all of them are errors but `ChatPart`, which had it already. `Patch` is made by the language, like `Option`: kept, cleared or set is all there is, so it stays closed.
- **Found on the way.** `extend JsError { ... }` passed the check and stopped the build as a bug in the compiler, in every release: the language makes that record itself, and neither half knew that a block could be for it. It works now. The same block for a `JsValue` did the same, and is refused (C0278), since such a value is held and turned into something, and nothing else.
- **And `with`.** `order with { Pounds = 1 }`, where `Pounds` is worked out from the fields, did the same, in every release too: it isn't a field, and that is what is said now (C0203). Looking for it showed a fault of `0.2`'s own, never released: where a program had taken the name of a library's field, `with` wanted the program's type for it. An editor's rename mixed the two up as well, and would have let a member take the name of a field that other lines read.
- **And one from the change before.** A generic function by its full name with its types written, `Acme.Orders.Same<int>(3)`, was "unknown name `Acme`", while `Acme.Orders.Same(3)` worked. Every way of calling by the full name goes through one place now. A pattern by such a name in a `foreach`, `foreach (Kind.One(n) in kinds)`, was taken for C#'s type before a name, and the fix it offered was wrong. It is read as the pattern it is.

## 2026-12-30: 0.2's twenty-second break: one name in the commands' JSON, and what `--live` asks

- **What was wrong.** `cairn check` said `files` for a count, and `cairn test` for a list. `broken` was a count in `test` and a list in `eval`. `was` was a score in one place and an object with a score in it in another. And `not_run` stood beside `everyTime`.
- **Decided.** Names are in camelCase, and a name is one thing in every command. `cairn eval` has the shape of `cairn test`: the counts, then `files`, each with its evals or with why it has none. `docs/commands.md` lists the names now, which nothing did, and what each was in `0.1`.
- **A test found the two that reading had missed.** It runs each command, collects every name with what it holds, and fails where one holds two things. The first run told of `in` (a function's name in `why`, an object in a hole) and `needs` (capabilities in `test`, declarations in `why`).
- **A file nobody can build yet** was in no count of `cairn test`'s JSON, though the run failed for it. It is in `broken`, as `cairn eval` had it.
- **`cairn eval --live` asks for what is missing,** as `cairn test --record` does, and `--live=all` asks everything again. The dear one is the one with more to type. `--live=missing` still says what `--live` does.
- **What that would have left behind.** `--live` used to clear a recording as it filled it, and the way that asked for what is missing didn't. After a changed prompt, every old answer would have stayed, and every run would have listed their lines. A row's older answer goes once the row has a newer one, as `cairn test --record` has it. That of a row the dataset leaves out for now stays: it was paid for, and may be asked for tomorrow.
- **Found on the way.** What it said it could cost was for every row, even where it would ask one. A fourth line in a dataset of three was quoted at the price of four rows. It says "1 of 4 rows" now, and the price of one.
- **Left as they are.** The names in a trace and in a log record, which aren't a command's: `trace_id` is what tools that read logs look for. And `cairn check --format json` of a file that isn't there still says so in words alone, which can change in a `0.2.x`.

## 2026-12-30: 0.2's twenty-third break, and the last: a promise nobody waits for

- **What was wrong.** `extern Result<void, JsError> Save(string text)`, bound to an `async` function by somebody who forgot the word, gave `Ok(())` at once. When the save failed, a moment later, nobody was listening, and Node ended the process.
- **There was more of it than the plan had.** The plan named `void`. A record whose fields may all be missing took a promise too, `Note(Text: None)`, since a promise has none of its fields: as a result, in a list, in a stream, out of a `JsValue`, and as an argument, where JavaScript forgot an `await`. A `JsValue` held one, and so did an `extern class` that names no constructor.
- **Decided.** An `extern` that isn't `async` is given no promise, whatever its result's type, and is told to write `async extern`, which works for a method and for a property as well. Inside a value, where that wouldn't help, the message says where the promise was. What a program does to hold a promise on purpose worked already: it names the class, `[Js("Promise")] extern class Pending { }`.
- **Heard, once refused.** Asking the engine whether something is a promise is done by listening to it, so its own failure, later, is nobody's surprise. The test goes on for 20 ms after four of them have failed, and the process lives.
- **Left as it is.** An object with a `then` that isn't a promise. Builders of queries have one, and `query.Where(...)` gives such an object to be held, not waited for.
- **What it weighs.** The first way cost 800 bytes of every program with a binding, and the smallest conversation had 1,150 left. Read as one more wrong shape, by the code that says those, it is 600.
- **A test that failed for whoever wasn't watching.** `an_interrupt_after_the_program_is_over_changes_nothing` had failed once before, and was put down to a busy machine. It fails each time it is started in the background, where a shell has what it starts ignore Ctrl-C: the script that stands in for Node slept through its own interrupt. Node puts that right for itself, so only the test was wrong.

## 2026-12-30: 0.2 made ready

- **What `0.2.x` promises** takes the place of what `0.1` did, on the same page. It says one thing more: the library may gain a method, a field and a case, since a program is ready for each now. And it begins with how to come from `0.1`: `cairn check` says what has to change, and answers and conversations saved by a `0.1.x` are read as they are, which the tests have held all along on files no change may touch.
- **The notes of a release said that something broke, and not what to write.** The page has promised both since `0.1`, and nothing had broken yet to show that only one was there. Each commit that breaks something says it, in the paragraph that begins `BREAKING CHANGE:`, and the notes have that under the line now.
- **Older programs.** The check that builds each release's programs looks at the tags of `0.2` too, from the first one there is.
- **A gap in Cairn was "planned for after v0.1".** After `0.2` that would have read as a mistake. It says that it is planned, and that no release is named for it.
- **A size read with the wrong tool.** The entry before this one has the smallest conversation 1,150 bytes from its limit. That was measured on a computer without `wasm-opt`. What people download goes through it, and there it is 156,111 bytes of 163,840: 7,700 to spare. The site's build stopped on that computer for the same reason, over a program that is 13,700 bytes inside its limit. It says now which of the two it can't tell.

## 2026-12-30: two people who hadn't built 0.2 read it

- **Two fresh reviewers and the fuzzer went through 0.2 before it was marked ready.** They ran some 300 programs through this compiler and v0.1.12's, and tried what the promises say. They found nothing that opens a hole. What they did find is fixed here, but for what is listed at the end.
- **A rule with a hole, found by the fuzzer.** A type is held to what it says it implements. `JsError` and `JsValue` are the language's own, with no file they are declared in, and the check asked for the file. So `extend JsError : ISaid { }` passed, and stopped the build. A function that knows both kinds was there already.
- **A fix that was called certain, and wasn't.** `cairn fix` wrote `outside: false` where the prompt was words in the program, whatever `system` held. With a letter in there, it would have said in the source that nobody else wrote any of it. It looks at both now, and for a conversation, whose `system` was given earlier, it only offers. Four others went the same way: a bound that an interface has to say too, one that a type of the program's name hides (it was put in and taken out by turns), `Some<long>(1)`, and `PublicKey(bytes)`.
- **Two more things that were taken and did nothing.** `extend Box<int>` was for every `Box`, and a method's own `<T>` in a type with a `T` was the type's. Decision 0141 says that type arguments which do nothing are refused, and nobody had looked there.
- **An option that isn't listed.** The host's options were checked by every name they have, and then copied by those that can be listed. One in between, `steps` say, was seen, passed and dropped. They are copied by the names that were checked.
- **A promise that may not be there.** `extern Pending? Start()`, with `Pending` the class of a promise, was refused for giving one.
- **Said better:** the names in the commands' JSON are all in `docs/commands.md`, and a test holds it to that. Two changes no compiler can tell anybody of weren't in the notes: that an `Instant` out of the database may be before the one that went in, and that an error of the library's saved as JSON by a `0.1.x` isn't read under its old name.
- **Left, and known:** a lazy object with a `then` of its own isn't told from a value. A row's old answer stays in a recording if the run that replaced it broke off. `cairn db plans` shows a `limit` the way it is asked. The Vite plugin passes over an option it doesn't know.

## 2026-12-30: the last five things that were taken and did nothing

- **Decided (0143).** Five finds had been put aside while 0.2 was built, since nobody had approved them and each can break a program. After 0.2 they would have waited for 0.3. Sanjay approved all five.
- **`Task.All` in generic code did less when nobody looked.** `await Task.All(xs, job, max: 1);` stopped at the first `Err`, and the same line with its answer read ran them all. The first was kept in 0.1.x on purpose, so as to break nothing. The place in the compiler that had to know whether anybody reads an answer is gone.
- **A grant is read before the program is.** That is why `--grant Nope` passed: it might have been a capability of the program's. It is looked at once more when the program is known. A built program has to know it too, and its module listed only the capabilities it uses, so `--grant Tracker.Label` would have been refused where the project declares `Tracker.Label` and nothing uses it. The module lists all of them now. Its loader has the language's own by name, for 779 bytes more in every program.
- **What a manifest grants is no flag.** `cairn run` hands the loader both in one `--grant`, and a wrong name in `cairn.toml` would have stopped the run as one nobody had typed. It is left out before it gets there, and still grants nothing without a word.
- **A field twice in a `with`, and a capability twice in a `uses`,** took a few lines each. The tests for calls and tools had had the first all along: only records were passed over.

## 2026-12-30: 0.2 is out, and packages have a plan

- **v0.2.0 is on GitHub, the site and npm.** Merged at 14:50, released at 15:08, approved on npm at 15:14. The film shop moved to it the same hour: two lines of its code changed, for a spent budget and a slow model by their new names, and its 43 tests and its scores are what they were.
- **The first try of a newcomer's command was wrong, and it was ours.** Checking the release, `cairn new shop` was taken for a fault in it. `cairn new` wants a starter as well as a folder, and says so.
- **Two packages can't be in one program yet, and that was tried first.** A method that one folder adds to `string` is seen in every file, `using` or not. A second of the same name is C0211, and the build stops. It was right for one project. It would be the end of two strangers' packages.
- **Where packages live was decided a month ago, and is decided again.** Decision 0008 had them fetched from git. An agent was asked the question without being told that, and came back with npm. What it said of GitHub's archives, of usernames, of Elm and of npm's rules was read again at the source, and held.
- **35 ideas had collected in Phase 8.** Twelve stay. Asked for the list by the maintainer, we went through it line by line, and found five that the plan had forgotten to give a place.
- **All of it goes into one pull request,** at the maintainer's wish, with two independent reviews at the end.

## 2026-12-30: two packages in one program

- **Two packages that both add `Slug()` to `string` build in one program, and each keeps its own.** That was the first milestone's bar. It worked at the first try. What it took to be right took the afternoon.
- **"The package's own wins" was half a rule.** One package made another's `Dot` its `IShow`, a second made the same `Dot` its `ITell`, and both interfaces ask for a `Show()`. Generic code for the second called the first's. What a name after a dot means there is the interface's to say, and not the file's. It took eleven lines of output, each of which could come from three places, to believe that it holds.
- **The first design had two ways of keeping a member.** The program's own were kept by their plain names, and a package's apart. It needed a set of who had added what, and a fourth answer to "which one is meant". Keeping everybody's apart, the program's too, took both away.
- **A type can't be made another package's interface by a third** (C0328). Two strangers could each do it, their own way. A record round the value does it, and the message says so.
- **No editions** (0145). `cairn = "0.2"` in a package says what it was written for. If one file must ever be read in two ways, a compiler looks there.
- **Nothing changes without packages.** The 230 programs of the corpus and the examples that build at all give the same bytes as with v0.2.0.

## 2026-12-30: what a package may do

- **A package may do what its line in `cairn.toml` says, and nothing without one** (0146). The compiler holds it to the capabilities, and the run to the names in them: `Net(api.stripe.com)` is one address, for that package, whatever the rest of the program may reach.
- **The plan's own rule was dropped.** It said that a package which uses more than its line doesn't build. Tried with a client that has reads and refunds, that means allowing the refunds in order to get the reads. Now what isn't allowed can't be used, and the rest can.
- **Nobody keeps note of whose code is running.** That was the first idea for the run, and every task, stream and handed-on function would have been a place to lose the thread. Each package that is held to a name gets its own copy of the library's functions that ask for something by name. The compiler knows already which package wrote each instruction, since a panic's line comes from there.
- **Limits were shared by packages with the same line, for an hour.** It saved some bytes, and a refusal then named whichever of them came first. Each has its own now.
- **A refusal said what to add, and could be wrong.** `deep`, used by `pay`, was told that its line would allow it with `Net(localhost:2)`. It wouldn't: `pay`'s line has to as well. The message says what is allowed instead, which is always so.
- **Two packages may each have a `shapes`.** JavaScript modules went by the name in `[modules]`, which is one package's business. A package's file is `package:charts/shapes` to the host now, in `cairn run`, in npm's command, in the bundler plugin and in what `--emit reach` prints. The last had been forgotten until a run of it showed three modules called `shapes`.
- **A test found what nobody had thought of.** One compares every built program with what its functions declare, and said that `Balance`, which declares `Pay.Read`, reaches the network without saying so. It does say so: `Pay.Read` stands for `Net` in the package that declares it. The test knows that rule now, and has a program that breaks it.

## 2026-12-30: a package is attacked, and fetched

- **An agent was set to write a package that sends something out unseen.** From inside a program it couldn't. It tried hosts and redirects, spellings of an address, calls through interfaces, functions and enums, two packages working together, and tricks with JavaScript modules, files, settings and models.
- **It got out through the tests.** A package whose folder is inside the project had its own tests, with a grant for them in its own `cairn.toml`, and `cairn test` on the project ran both. So a stranger's code ran with what the stranger had allowed it. `cairn eval` did the same. Neither was in a release. A package's tests run only where its folder is named now, and the command says which it left alone (0146).
- **The first way of leaving them out went by the project's own list of packages.** The attacker's folder had a package inside a package, and a `cairn.toml` that couldn't be read. Now where one on the way can't be read, any other project in the folder counts as a package until somebody names it.
- **`cairn add`, `update`, `remove` and `fetch`, and `cairn.lock`** (0147). What to ask the registry and what to write is one function in the compiler, asked again from the start after every answer. So it has no state to get wrong, and the native command and npm's can't differ. A test runs both beside each other and compares what they say and what they write, to the byte.
- **The oldest version that will do, not the newest.** With that there is nothing to solve. It took a page, where a solver would have been the largest part of the milestone.
- **"It asks for `Nothing`."** The first package tried was reported as wanting a capability called that. `uses Nothing` is how a type says that it uses none.
- **CI found three mistakes in the last push that a quick check here hadn't:** a test of the file host that lacked a table which the loader has now, an `await` missing in npm's `cairn eval`, and npm's command calling a circle of packages "a package that wasn't read".

## 2026-12-30: a package is given away

- **`cairn publish`** (0148). It builds the package as a program of somebody else's would, runs its tests, compares what it offers with the version that is out, packs it and asks. npm sends it.
- **npm tells the world where on your disk an archive was.** The first package we published, to a registry on this machine, came back with `_resolved` and the whole path of the archive in the public record. For most people that path has their name in it. Handed a folder in place of an archive, npm leaves it out. A test looks for the path and the user's name in everything that is sent.
- **A scope can have a registry of its own in npm's settings,** and it wins over the one a command names. So a package could have been compared with one registry and sent to another. npm is told the address for the scope as well now.
- **What is offered is read from what is written, and nothing is checked.** The older version may be one that this Cairn wouldn't build. What was hard is which additions break somebody: another case of an enum, unless it says that it may grow, and a method that every type of an interface now has to have.
- **The guide is followed by a test,** both ways, its files saved and its output compared ([packages.md](../packages.md)). It found two lines in the wrong order, and that a line for a folder has to go before `cairn add` can put the published one there.
- **A built project's types said a file's name natively and the project's from npm.** Two published packages that should have been the same differed by that one line. Both say the project's now.
- **Nothing in the list of commands is "not built yet" any more.** `publish` was the last one, so the code that said so is gone.
- **CI on the last push:** npm's command on Windows showed a package's path from the short name of the folder it ran in (`RUNNER~1`), and the native one didn't. The shorter of the two ways to write it is the one that is shown.

## 2026-12-30: two strangers and a package

- **Two agents who had never seen Cairn, and never met, had the docs, a registry on this machine and one task each.** One wrote a package that prices parcels, and published it three times. The other found it by name, allowed it one address, priced its parcels, went through an update that broke its `match`, and got everything back from a clone. An address it hadn't allowed was refused by the package's name, and so was a redirect to one.
- **A small version could stop a TypeScript project.** Asking for a new permission counted as "something more", so `0.1.1` could want the clock. A Cairn program is asked about that first. npm takes `0.1.1` without a word, and then the package doesn't start. Asking for more is a break now.
- **`cairn add` didn't say who.** Its own advice, for a name it can't find, is to look at who publishes a package. Nothing showed that. It says it now, with whether the registry has proof of the source, what the package says of itself and where its README is.
- **`cairn update` didn't say what.** `cairn publish` had worked out what changed, for the author. The one who has to live with it was told two numbers. The same comparison is made again from the two sources on the disk.
- **A refused run named more than was needed.** The package's line had one address, and the run was told `--grant Net`. That a package is held to less is in the built module already, so the run says what is enough for it.
- **"Its tests don't pass" was said of tests that don't build.** The first error is shown now, and of those that fail, which.
- **On Windows, Node warned about how npm was started:** as a list of words, through a shell. CI's test of what the two commands say saw the warning. It is one line now, of words that were checked before.

## 2026-12-30: where the server's memory is

- **Cairn's server holds a quarter to a third more than TypeScript's, and it isn't the program's data.** Both have 4 MB of their own in use outside the engine's heap. Cairn's process has 28 MB more there that was used once and never given back, TypeScript's 10. Those are the engine's compilers, which run for milliseconds and leave their workspace behind.
- **No setting closes it.** More than ten were tried on this Mac and six on one of GitHub's Linux machines. Switching the good compilers off does it, and takes the speed from every program.
- **A saving of 2.5 MB was nearly written down from two runs of each.** A third pair said the opposite. Six of each, taking turns, said 2 MB. The benchmark's five long rounds said nothing at all, so both changes went out again.
- **Two claims in the record were wrong before anybody read it.** That the difference doesn't grow with the load: it does, at the limit of what each can answer. And that Linux's allocator had been tried: those runs had never started, and their lines were missing from the log. Both came out when the sentences were held against the files.
- **Ten megabytes seemed to have crept in since 14 December,** 84 then and 93 now. December's server, built again and loaded the same evening as today's, holds as much as today's. The machine had changed, and not Cairn. A number from another day is no yardstick.
- **The slowest 1% is over its bar again,** 1.30 times TypeScript's against 1.25. Nobody had looked since 14 December.

## 2026-12-30: two reviews, and a stranger's code that ran

- **Two agents with no part in the work went through the phase,** one to break in and one to find what isn't so. A third scored it: 70 of 100, up from 68. They found one critical hole and five high faults, none of which had been in a release.
- **`cairn check` refused what `cairn run` did.** JavaScript that a package brings needs a yes in your `cairn.toml`. Without one, `check` said so, and `run`, `test` and `build` loaded the file all the same. The test that was there bound a function that uses the clock, which is refused for a reason of its own, so it never got that far. The new one calls nothing, and looks for the file that the JavaScript would write.
- **A list that was honest about everything but one file.** `cairn publish` shows what goes out, and `src/main.crn` isn't on it. The Wasm module in the parcel was built from the whole project, `main.crn` too, with every piece of text in it. It is built from the list now.
- **What a permission stands for could change behind its name.** A package used `Deep.Read`, which another package declared as a narrower `Clock`. The other's next version said `Net`. Your line allowed `Deep.Read`, nothing had asked for more, and the network was open to it, where your program had it. The lock keeps what each name stands for, and one that stands for something else now asks again.
- **A Mac reads `SRC/` as `src/`.** The archive's reader didn't, so code in capitals was compiled and never mentioned. Such an archive isn't taken.
- **A package could write in `AGENTS.md`,** the file that coding agents read before anything else, by giving a module a sentence for a name. A name is letters, digits and a few signs now, and only your own lines are shown there.
- **Two ways never to finish.** `update` held a package back, another one needed it, and it held it back again. And a length of `1e-300` in an archive moved its reader on by nothing at all. The second was found by reading round the first reviewer's find, which was a slow archive and not an endless one.
- **What `cairn publish` had let pass as small:** a type that can't be a key any more, a class that wants something to be made of, a type of the same name from another package. All three stop somebody's build. It compares what the types mean now, and not how they are spelled.
- **One of the reviewers wrote a plain `cairn publish` into a script of its own,** against what it had been told. The machine's permission check refused the script before it ran, so nothing went out. It said so itself.
- **Left for Phase 9:** a trace that says which package made a call. The budgets for one caller need the same thing, a run that knows on whose behalf it does something.
- **GitHub's own scanner found what three reviews hadn't:** the reader that looks for imports in a package's JavaScript was made of patterns, and a file full of comments that never close had it look for the end again from each of them. It is read by hand now, once. Old and new agree on 431 files that people wrote.

## 2026-12-31: v0.2.1 is out, and two small things it showed

- **An unlucky port failed a test.** The approver in `tests/host/agents.crn` refused any call with "666" in it, and once the stand-in shop's address had it in its port, so every refund was refused. It looks at the order's number now.
- **Cloudflare hid a package's version.** It took `slugs@1.3.0` on the new page about packages for somebody's address, and a reader that runs no scripts, as an agent doesn't, was shown "[email protected]". Versions are marked now as something to leave alone.

## 2026-12-31: keys behind a hatch, and an audit that knows who calls

- **Any secret could nearly have been a key.** The first version of `HmacKey.Import` took whatever the host held. Then a program with a password meant for one address could have had a tag made of it, and a tag is something to try passwords against, offline, for as long as one likes. The host says what a key is for now, or it is none.
- **A key of three letters makes a perfectly good tag.** That is the trouble with it. Under 16 bytes it is refused, and the message doesn't say how long it was.
- **The seeded generator would have been the worst place for a nonce.** Tests draw the same numbers each time, on purpose. This cipher falls apart when one number is used twice. `Seal` asks the host's own generator, in tests as well, so a sealed value differs from run to run and a test looks at what `Open` gives back.
- **Sixty changes of one byte, sixty refusals,** and what Node's own code sealed opens here. The tags are held to RFC 4231's, the signatures to RFC 8032's.
- **`cairn audit` knows who calls.** Of eleven ways a program can have a flawed package, it tells five kinds apart. The first version of its test had an error in the program it tested, and the audit said so: "whether your code calls it can't be said: its code has errors". A fair answer to a bad test.
- **It nearly said that a package nobody calls is loaded all the same.** That is so for npm's `cairn run`, which hands a program every module on its list. The native one hands over only what the program binds. So it says "may".

## 2026-12-31: a website on tape

- **A test's web requests come from a file now,** the one its model's answers were in already. Recorded once, then nothing is sent. A timeout, a dead host, a 503 or half an answer is one line written by hand.
- **A test that had ended wouldn't leave.** A line with a mistake in it was reported, and then the command sat there. Nothing was looping. The request's time limit was a real clock of thirty seconds, and the process waited for it. A request that is answered from a file has no clock now, which also keeps a slow machine from failing somebody's test.
- **It said "3 requests sent" about three it had refused to send.** It counts what left.
- **A misspelt `cut` passed,** and the test then tested a whole answer. A request's line has ten keys, and any other is refused.
- **An old fault turned up on the way.** A test that was sent bytes that aren't text couldn't pass, in 0.2.1 either: the response's own copy counted as something the test had left lying about, and the test had no way to free it. Streams had it right.

## 2026-12-31: a reviewer with a stand-in shop

- **"No orders" after buying one, and the test passed.** Tests that share a recording shared its answers. That is right for a model, which knows nothing of who asked before, and wrong for a shop. The reviewer bought something in one test and was given another test's answer from before. Each test has its own requests now, and one that lacks an answer sends all of its own again.
- **A signed request could be recorded and never replayed.** The recording signs with the real key and the replay with the stand-in, so the address was another one. The runner knows what a held key made, and writes `***` for it on both sides.
- **A program with a type called `HmacKey` stopped building.** There is a list of the names that came later, so that a program's own win over them. Three names weren't on it.
- **The audit said "nothing in your code calls it" of a package that ran.** Once it was called by its second name, and once by the project's own JavaScript. It counts every name now. Where your code calls JavaScript of yours, it says that it can't say.
- **The list of what looks like a token looked in one place,** the fields of JSON. It looks at headers, addresses, redirects and forms as well.
- **What held:** no request left without `--record`, none went to a host that wasn't granted, and no key for signing could be read or used for anything else.
