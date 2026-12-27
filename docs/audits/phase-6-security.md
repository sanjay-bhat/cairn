# Phase 6 security audit

26 December 2026. Release v0.1.3, commit b76a698. Done by an independent general-purpose agent, Claude Opus 5.6 (`claude-opus-5-6`), with no part in the phase's work. Effort: `xhigh`, as it was launched (the agent can't see its own setting).

The report below is kept as it was handed back. Its programs (`repro/`) aren't in the repository: what they show is held by the tests the table names. Only the Status column changes, as findings are fixed.

**Result: 2 High, 1 Medium, 2 Low, all Open when it was handed back, and all fixed since. No Critical.** No program reached anything outside its grant, no SQL got past the checks, and no agent changed something after reading outside text without a yes. What failed is what failed in Phase 5: a key left in answers when a part of the loader is dropped, and small files that take the compiler minutes.

## Scope and method

**What was read**
- **The new libraries:** `std/agents.crn`, `ai.crn`, `mcp.crn`, `db.crn`, `env.crn`, `secret.crn`.
- **The new host code:** `llm.mjs`, `mcp.mjs`, `db.mjs`, `db-sqlite.mjs`, `db-engine.mjs`, `db-command.mjs`, and most of `recordings.mjs`.
- **What changed since v0.1.0:** the loader; `runtime.rs`, which decides what parts of the loader a program gets; the checks of tools, state and `uses`; the native command's `mcp.rs`, `mcp/schema.rs`, `project.rs` and `test_cmd.rs`; the npm command.
- **In part:** the SQL checker, `schema.rs`, `services.rs`, `migrations.rs`, `inside.rs`.
- **Supply chain:** the release and CI workflows, `next-version.sh`, and a search of every workflow for unpinned actions, token scopes and untrusted input.
- **Claims:** SECURITY.md, the threat model, `promises.md` and chapter 5 of the spec, each treated as something to break.

**What was run**, on Node 24.20.0 on an Intel Mac. "Given" is the native command built from this commit. "Released" is v0.1.3 as people install it: the native macOS command and the npm package. **Every finding below was confirmed on the released native command, and the timings are its own unless another is named.** The given command is eight to nine times slower at the same work, so its timings aren't quoted. What held was mostly tried on the given one; the database's links, recordings, limits on models and code mode were tried on the released npm package too.
- **Hostile source:** 35 generated programs and 16 SQL projects, for time and memory.
- **Mutation:** 38,307 checks of mutated programs and migrations that use the new libraries (two seeds, given command, through `cairn mcp`). No crash, no hang. Most had a syntax error, so this reaches the parser and the checker more than what follows.
- **Permissions:** 52 ways of naming a tool that uses `Net`, 33 attempts to reach or forge what the libraries hide, 16 ways of keeping one caller's state for the next, and 8 ways of hiding `Agent`.
- **Agents:** a scripted stand-in for a provider, on 127.0.0.1, whose turns say which tool to call.
- **Keys:** stand-ins that repeat, split, escape or redirect a made-up key.
- **A tool server:** hostile messages over HTTP and over standard input.
- **The database:** about 30 statements, costly queries, and links in place of its files.
- **Recordings, code mode and `cairn mcp`:** see "What held".

No real model, key or outside service was used. Nothing in the repository tried to steer this audit.

**Not covered**
- Deno, Bun, workerd, Linux, Windows, and any browser: the playground, the page kit (5-8 wasn't tried again) and the site's headers.
- The project's own fuzz targets and test suites, which GitHub runs on every push.
- Whether the compiled WebAssembly is right for the new types: a wrong build that changes what a program does wasn't looked for.
- `check/std_ns.rs`, `check/db.rs`, `codegen/db.rs`, `manifest.rs`, most of the SQL parser and `lsp.rs` were not read closely.
- Real providers: how they behave is taken from the code's own account of them.
- Two processes racing to swap a file for a link between the check and the opening. The code looks again after opening (read, not run).
- 5-2 and 5-5 to 5-10 weren't tried again.

## Findings

| ID | Severity | Where | What, and how to reproduce | Status |
|---|---|---|---|---|
| 6-1 | High | crates/cairn-compiler/src/codegen/runtime.rs (the `llm-hooks` region); loader.mjs:5999-6006 | **A program that doesn't use `Std.Ai` gets answers with the model's key still in them, and can be given the key as a setting.** The build drops `llmHides` with the rest of the model's code, so the host no longer knows that `[llm.fast]`'s key is to be hidden. With `Std.Http` alone, reading a service's `/log` printed `Bearer sk_demo_…`; the same program with a `Llm.Text` it never calls got `***`. This is 5-4 again, for the keys Phase 6 added. `repro/6-1/run.sh`. | Fixed in f7aaac2, tests `tests/host/unasked.mjs` and `a_models_key_is_no_setting_of_a_program_that_asks_none` (`crates/cairn/tests/secrets.rs`) |
| 6-2 | High | crates/cairn-compiler/src/schema.rs (`object`) | **A few kilobytes of source hold the compiler for minutes.** A record of 1,000 fields costs 0.15 s each time a schema is made of it, and one is made for every `Llm.Ask<R>` and `[Tool]`. 40 questions (11 KB) took 5.9 s, 40 tools (11 KB) 11.3 s, and 500 questions (27 KB) 71 s. `cairn mcp` answers nothing meanwhile, not even `ping`. A file may be 2 MB. `repro/6-2/run.sh`. | Fixed in f7aaac2, test `a_large_type_asked_for_often_is_made_once` (`schema/tests.rs`) |
| 6-3 | Medium | crates/cairn-compiler/src/check/state_report.rs:288-327 (`tools_count_as`) | **Tools that call each other take time that grows with the square of their number.** 1,000 (57 KB) took 3.9 s and 2,000 (117 KB) 14.4 s. The same 1,000 functions without `[Tool]` took 0.12 s. `repro/6-3/run.sh`. | Fixed in f7aaac2, test `thousands_of_tools_that_call_each_other` (`crates/cairn-compiler/tests/hostile.rs`) |
| 6-4 | Low | crates/cairn-compiler/src/codegen/llm.mjs (`LLM_STEPS`, `gives`); std/agents.crn (`Chat.Save`) | **`chat.Save()` keeps a key that an answer gave in two parts.** The text a program is given is cleared again once its parts are joined. The answer as it came, which `Save` writes out, isn't. A provider that sent the key as two text blocks gave `***` from `chat.Text`, and both halves from `Save`, which the program put together. `repro/6-4/run.sh`. | Fixed in ad0a64d, cases `a key over two parts of a turn` (`scripts/test-llm.mjs`). A turn that calls a tool kept them too |
| 6-5 | Low | SECURITY.md; docs/threat-model.md; `cairn run` | **Nothing says that a project grants itself what it likes.** A single file is granted only what is typed. A project is granted what its own `cairn.toml` lists, with no word on the screen: any variable of yours by name, any host, and since this phase a model's `key` and `url`. A copied project whose manifest named `DEMO_CLOUD_SECRET` sent it on the first `cairn run .`. `repro/6-5/run.sh`; `cairn-llm.toml` beside it is the same by a model's `key`. | Fixed in f7aaac2: SECURITY.md, the threat model and the guide say it. Showing what a manifest grants the first time isn't built |

### Details

**6-1, a model's key in an answer**

- **Attacker:** whoever wrote the program, a model for instance, in a project that names a model. The program has `Net` for a service that shows what it was sent: a gateway to models with a log page, say. The key got there by an earlier run, as in 5-4.
- **Smallest program,** after any run that asked the model:

  ```cairn
  using Std.Http;
  uses Net;
  Console.Print($"{(await Http.Get("http://127.0.0.1:8911/log")).Map(r => r.Text())}");
  ```

  `cairn run --grant "Net(127.0.0.1:8911)" --model "fast=openai/demo key DEMO_MODEL_KEY url http://127.0.0.1:8911/v1" log.crn`

- **Expected:** `authorization=Bearer ***`. **Got:** the whole key, on the released native command and the npm package, from flags and from a project's `[llm.fast]`.
- **The second half:** with `--model "… key DEMO_MODEL_KEY …" --grant "Env(DEMO_MODEL_KEY)"`, a program without `Std.Ai` starts, and `Env.Get("DEMO_MODEL_KEY")` gives it the key. With `Std.Ai` in it, the run is refused, as the spec says of every run. Whoever starts the run has to type that grant, and in a project the same grant is refused either way, so this half alone would be Low.
- **What it breaks:** "Every answer, from any host, is cleared of every key the run's host holds, whether or not the program asks for one" (threat model); "every answer the program is given, `Http`'s too, is cleared of it" (chapter 5); "which the program never sees" (`cairn run --help`).
- **A test holds it in place:** `runtime.rs` asserts that a module with requests and no model has no `llmHides`.
- **Suggested fix:** keep what names the keys to hide wherever `cairn:http` is bound, and refuse the grant there too. A test could go through every pair of libraries and check that a key is hidden in each, so that the next region dropped is noticed.
- **Tried to disprove it:** a secret named with `--secret` is cleared in the same program, so 5-4's own fix holds. It is only the model's key.

**6-2, schemas that are slow to make**

- **Attacker:** whoever wrote the file: a model that writes programs for an agent using `cairn mcp`, or the author of a project that is only opened or checked.
- **Cause, from reading and a sample of the running process:** for each field, `object` compares its name with every one before it, and works out the plain form of both names again each time (`symbols::loose`). 1,000 fields is half a million comparisons and a million new strings. The schema isn't kept, so the next question about the same type starts over.
- **Expected:** SECURITY.md says that the compiler "stops with an error (never a crash or a hang) on types, `match`es and generic code built to be enormous".
- **Where it reaches:** `cairn check`, `cairn mcp` (a `ping` sent after the check waited 5.8 s with it), and the editor's server (a hover waited 5.9 s). The npm command took 9.4 s for the 40 questions.
- **Where it doesn't:** code mode checks in a worker with a time limit of its own. The host's thread was never held for more than 23 ms.
- **`Json.Read<R>`** of the same record, 40 times, isn't slow.
- **Suggested fix:** keep the plain names in a set, and keep each type's schema once made.

**6-3, tools that call each other**

- **Cause:** for each tool, everything it can reach is walked twice, to learn whether it changes something and whether it brings text from outside.
- **Why Medium and not High:** it needs far more source than 6-2, a hover in the editor wasn't held up, and code mode's limit holds. Without a fix it still grows: ten times the tools is a hundred times the wait, inside the 2 MB a file may have.
- **Suggested fix:** work the two answers out once for the whole graph, from the tools that use something back to those that call them.

**6-4, a key in a saved conversation**

- **Attacker:** a program with `Llm` and `Agent`, and a provider or gateway that repeats the key in pieces. That is unusual, and such a gateway holds the key already. It is a finding because the second clearing was made for exactly this case, and `Save` goes round it.
- **Suggested fix:** when a joined text had a key in it, clear the parts too, or refuse to keep that turn.

**6-5, a project that isn't yours**

- **Attacker:** whoever publishes a project for others to try. The person, or their coding agent, runs `cairn run .` as they would any example.
- **Not a fault in the check:** chapters 3 and 6 say that `[run] grant` is what `cairn run` grants. But Cairn is presented as a language whose programs can touch only what they are granted, and the pages on security don't say who does the granting here.
- **Suggested fix:** say it in SECURITY.md and the threat model. Better, print what a manifest grants the first time a project is run, or whenever that has changed.
- **`cairn mcp` isn't affected:** its `test` tool left out a project's tests that need `Env` or `Net`, though its `cairn.toml` granted both and `cairn test` ran them.

## What held

- **Naming a tool is charged for what it uses.** 52 places were tried: defaults, fields, properties, lists, maps, options, tuples, generics, lambdas, interfaces, extensions. None hid `Net`. 36 were refused for it, and 16 for some other mistake first, so those show less. `Agent` couldn't be hidden either: behind a function type, an interface, a generic call, or a `Chat` made elsewhere.
- **What the libraries hide stays hidden.** 33 programs tried to make a `Tool`, `Db`, `Sql` or `Secret`, take one apart, extend it, call a private member, or bind `cairn:llm`, `cairn:db`, `cairn:env`, `cairn:mcp` or `cairn:http`. All were refused but one: `CAIRN:env` passes the check as the name of some other module, and at run time it is a module nobody gave, so the program doesn't start.
- **One caller's conversation doesn't reach the next.** A `Chat` kept outside a handler is refused (C0295): alone, in a list, a record, an option, or behind a function. So is a tool that keeps state. 11 of the 16 programs were refused for this, four had other mistakes, and one was accepted and keeps nothing of a caller's (a `Tool` in a top-level `let`).
- **Outside text and the yes.** After a page was read, no payment was made without a yes: in the next turn, the next question, a helper agent, a conversation saved and opened without the page's tool, one saved half way, one interrupted while the page was being fetched, or one whose question timed out. Over MCP, a tool's own helper agent, conversation, reopened conversation or background tasks made no payment.
- **25 ways of hiding where a top-level text came from** were all marked as from outside.
- **What is approved is what runs.** Repeated names in the arguments were settled before the question, not after. Hidden, right-to-left and control characters were written out. Letters that only look alike (Cyrillic for Latin) are shown as they are.
- **SQL.** `{x}` inside quotes, comments, names and `order by` is refused, and so is SQL that isn't written in the call. `insert … returning` through `Db.Query` asks for `Db.Write`. No `pragma`, `attach`, `vacuum`, `load_extension`, file or random-data function, table function, `with recursive` or schema table is taken.
- **The database at run time.** A costly join ended at 10 s. A 20 MB text was refused. 300 questions at once were all answered, with two Node processes in the one sample that caught them running: the program's and the database's. Links in place of the file, its folder, `-wal`, `-shm`, `-journal`, the `db` folder or a migration were refused by both commands, and the file outside was untouched.
- **Models.** A key didn't follow a 302 or 307. Ten bad addresses were refused, among them plain `http` to `localhost.model.invalid`, `127.0.0.1.model.invalid`, `2130706433` and `0.0.0.0`. 40 questions at once under `calls 5` got 5 answers. `Llm(m)` didn't cover another model. A key in a tool's arguments, a tool's name for a property, an id or broken JSON came back as `***`, escaped or not.
- **Recordings.** Paths and links out of the project were refused for reading and writing, before any question was asked. No key was in a recording whose answers repeated it three ways.
- **A tool server over HTTP.** Another `Host` or `Origin`, wrong content types, batches, odd ids, deep nesting, `__proto__` and numbers too large were each refused or handled. After a panic it went on, and the caller learnt only that the work may have been done.
- **A tool server over standard input.** A 300 MB line was refused with memory at 244 MB, and the next message was answered. 20,000 calls at once got 20,000 replies, those past its limit an error that says it is busy. Nothing a tool printed or panicked with passed for a message or a line of the log.
- **`cairn mcp`** read nothing outside its folder, and ran programs with nothing granted, stopped at 10 s.
- **Code mode** refused all six libraries that need a grant or a database. Its memory limit held for text, `Bytes` and `Buffer`, and its output limit held. Over 150 runs the host's memory went from 169 MB at the 50th to 195 MB at the last, which I didn't follow further.
- **The release.** Every action the workflows use is pinned to a commit. (The example in the Action's own README pins by tag, not by commit, and names v0.0.68.) The jobs that build hold no token that writes. The version is digits only. The npm package has no install script and no dependency.

## Since the last audit

**Earlier findings still open:** none is listed as open. Tried again on v0.1.3:
- **5-1:** two names of 40,000 letters now take 0.1 s.
- **5-3:** the memory limit holds for text, `Bytes` and `Buffer`.
- **5-4:** holds for secrets, and is back for models' keys (6-1).
- **5-11:** the signing job now takes each job's files by name (read only).

**What got worse**
- **Keys.** Phase 5 made the clearing of answers independent of what a program uses. Phase 6 added a second kind of key and tied it to `Std.Ai`.
- **Time to check.** Phase 5 bounded slow checks one by one. The two places added this phase that work over a whole type or a whole program, schemas and what tools count as, came without a bound. A budget for the check as a whole would cover the next one too.
