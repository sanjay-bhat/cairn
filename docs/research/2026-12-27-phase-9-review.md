# Review of "What could go into Phase 9"

*A second agent's review of [the report](2026-12-27-phase-9.md), kept as it was handed back. [Decision 0130](../decisions/0130-phase-9-is-dolmen.md) says what was decided.*

27 December 2026. Repository read at `883317f`; nothing in it changed, built or run.

Tags: **[C]** I opened the source or the code. **[S]** seen only in search results or second hand. **[I]** my judgement. Web pages were mostly read through a tool that summarises; the advisories, registry figures, Twenty's code and PraisonAI's patch I read raw.

## My own answer, before opening the report

Replace the notebook. Don't pick a feature theme for a language nobody outside uses; make Phase 9 depend on evidence. The strongest technical candidate is reaching a host or database people already have (Postgres, edge). Next come the gaps in ordinary programs. "No Phase 9 yet" is a serious option.

So I started near the report. That is a reason to distrust my agreement with it.

## Verdict

**Accept with changes, and the changes are large.**

- **Keep:** dropping all five old phases; what it moves earlier; a test before any building; most of its sources, which are honest.
- **Don't accept:** the five-milestone Postgres theme as the recommended Phase 9, or its main reason, that nobody else checks this when compiling. That reason is wrong.
- **Default:** nothing is planned after Phase 8. Row ownership for existing products is the leading *question*, with a harder test than the report's.

## 1. The sources

| Claim | Verdict | What I found |
|---|---|---|
| CVE-2026-55583 (Twenty) | **Confirmed; the most important part is missing** | The hole is as described [C]. The report didn't look at the fix. Release 2.9.0 has a typed `WorkspaceScopedRepository`, whose every method needs a `workspaceId`, and a lint rule, set to "error", that refuses the raw repository [C]. The rule's file isn't in 2.8.1 [C]. So this team made the mistake a build failure, in TypeScript, without a second language |
| CVE-2026-47408 (PraisonAI) | **Confirmed; its fix breaks the report's own test** | The patch checks that the issue is in the workspace, then runs the same lookup by issue id alone [C]. By chapter 8's rules Cairn refuses the *fixed* version too (I read the rules, I didn't run it) |
| "78 of 200+" | **Confirmed, with the caveats it gives** | Also: 84 findings, 31 filed as GitHub advisories, each said to be reproduced on a running copy. How products were picked isn't said. The author promotes his own isolation checker, so he gains from a high number [C] |
| 603 Supabase apps, 120 exposed | **Numbers confirmed; wrong evidence for this theme** | Tested with only the public key, signed out. In such apps the browser reads the database directly, so there is no server query for Cairn to check [I]. The page doesn't say whether the rows were private. It offers its own scanners [C] |
| Temporal survey | **Confirmed; used selectively** | All five figures are right. The question was what limits the team's productivity, several answers allowed, asked only of people who use AI agents. The same chart has security, compliance or data governance at 24.4%, below approvals (27.6%), and the report leaves it out [C]. Temporal sells the cure for its top answer |
| Stack Overflow 2026: Postgres 58%, SQLite 42% | **Confirmed second hand** | Two further secondary pages agree [S]. I didn't reach the official results. One gives about 12,000 answers to that question, not the survey's 30,000. "Most possible users are on Postgres" is an inference |
| wasmtime-py issue 283 | **Confirmed; the conclusion is a little strong** | Open since June 2025. A comment of November 2026 says some GC types in a signature abort the whole Python process [C]. That makes it impossible the way Cairn is built today, not in principle |
| Staal | **Confirmed; the lesson is overstated** | 1 star, made 19 October 2026 [C]. PyPI figure not checked. A ten-week-old project with no users doesn't show that "a list of features doesn't bring anybody" |
| BAML | **Mostly confirmed** | 9,724 stars; 289,265 npm downloads last week; its effect system is described as skipping tests [C]. "Named customers" is too strong: the page shows logos under "used by engineers at" |
| Xint (counts against the theme) | **Confirmed** | 66 of 238 against 22 of 196; simple ownership checks in small new apps were mostly right [C]. The large app was a content system moved from PHP, not said to be multi-tenant |

Not checked: the LangChain, Pydantic, Airflow, Gleam, Roc and MoonBit claims, and the skill counts.

## 2. "Nobody else checks the owner of rows when compiling"

**Wrong as stated.** The repository's own two earlier research notes already name two research systems that do it, and the report says it read them.

| What | When it acts | How close |
|---|---|---|
| `@kz-d/prisma-where-required` (npm, August 2023) [C] | TypeScript's type check | **Direct counterexample.** Mark a column in the Prisma schema, and a query without it in `where` doesn't compile. Weak: any number passes, `undefined` switches it off, and `or` is awkward. 548 downloads last month, last published in 2023 |
| Twenty's typed repository and lint rule [C] | Type check and lint | Same result for their app |
| `mcp-tenant-isolation` (npm, August 2026) [C, its own readme] | Before running, in CI | Parses TypeScript, Prisma, Drizzle and raw SQL; "every query" needs a tenant filter. By pattern, admits false alarms. 54,046 downloads last month but 5 stars, so probably machines |
| `tenant-guard` (npm, August 2026) [C, its own readme] | CI, plus real SQL as the app's role | Lookups by bare id in routes; also finds foreign keys that cross tenants |
| Bylaw for Ecto (Elixir) [C] | On the built query | Required keys in `where`, each half of a `union` too. Its docs call it static, but it validates a query value, so probably not at compile time |
| EricksonLopez analyzers (.NET) [C, package page] | When compiling, as a warning | Dapper queries without the tenant helper |
| UrFlow (2010), STORM (2021) [S; abstracts] | When compiling | Stronger than Cairn's rule: policies over the data, proved. Research, on Ur/Web and Haskell |
| Semgrep's Rails rule for unscoped `find` [S] | Static | One framework |

**What survives, and I think is true [I]:** I found no maintained tool that *refuses by default* over whole SQL statements (joins, subqueries, `on conflict`, cascades), needs an owner value that can only be made in one file, and lists every exception up the call chain. That is a better version of something people have, not something nobody has. The low use of the direct counterexample is also weak evidence that few people go looking for this.

## 3. The theme

**Is there a buyer? No evidence of one.** The holes are real, which shows a problem and not a wish for this cure. The three free routes are row security, a typed wrapper with a lint rule, and a run-time guard. Each covers *all* of an app's TypeScript. Cairn covers only the functions moved into it, so the queries left behind, which are most of them, stay unchecked. The report's answer to that is M5, the first thing it would drop. Twenty is the best possible customer for this theme and solved it in one release without leaving TypeScript.

**False alarms are likely, and mostly cheap.** Check first, then look up by id, is ordinary code. One of the report's two leading examples was fixed exactly so. But a false alarm costs little if the query can be rewritten in one statement (`issue_id in (select id from issues where workspace_id = {me})`), and the rewrite also closes the gap between check and use. What would kill the idea is needing `EveryOwner`, not needing a rewrite. The report's test counts the wrong one.

**A real app gives a warning.** Twenty's lint rule lists 21 entities that don't fit a single workspace column, and 6 more that have one but are mostly read across workspaces: sign-in, routing, sync, file storage [C]. In Cairn those become `EveryOwner`, which lifts the rule for a whole function.

**How big is Postgres?** The report counts about 6,800 lines. That is only the checker. I count, all for SQLite:

| Part | Lines |
|---|---|
| `src/sql/` | 6,785 |
| `check/db.rs` | 732 |
| The host side (`db.mjs`, `db-engine.mjs`, `db-command.mjs`) | 1,487 |
| Tests in `tests/sql*.rs` | 1,372 |
| The two scripts that make random statements | 858 |

- **Carries over:** the owner logic (`owner.rs`, 1,039 lines, written on tables, keys and conditions), names, scopes, nulls, and the shape of the tests.
- **Mostly new:** the lexer, the grammar and the functions, each written to SQLite's own rules. There is no seam for a second dialect: three types in all, `strict` demanded of every table, and `postgres` refused by name.
- **New host work:** a pool, cancelling, types as text, a read-only transaction. A different engine process is no help.
- **New ways for the owner rule to be unsound,** which SQLite's version avoids by refusing them: triggers, views, functions that run as their owner, inherited and partitioned tables, `search_path` deciding which `orders` is meant, operators that can be redefined, and collations under which `=` takes `Ana` for `ana`. The last is one of the three holes a reviewer already found in the SQLite version. A dump of a real app will contain several of these. (Postgres's behaviour here is from my own knowledge, not looked up.)

**Cost to keep:** a new major version a year, extensions (each with its own types and operators), at least two drivers, and dumps whose text changes. For one person that is a standing tax, and an error in it is a security hole in the one promise being sold. "Large" is fair for building it; keeping it is understated.

## 4. The go/no-go test

**It can pass while the idea is bad:**

- **The wrong rival.** It compares Cairn with plain TypeScript. The real choice is TypeScript with a typed wrapper and a lint rule. If that also leaks nothing, the reason is gone, and this test would still say go.
- **"No Cairn try that builds leaks" is close to certain,** since the compiler refuses them. It tests the checker again, not the idea.
- **An unfair hint.** Cairn's arm is told by its schema who owns each table. The TypeScript arm must be given the same words.
- **Part 3's bar is loose.** With a third of statements exempt, the promise means little.
- **Nothing in it asks if anyone wants this.** The report admits that.

**It can fail while the idea is good:**

- Twenty small new endpoints are the case Xint says models get right. The holes are in grown code with helpers that look up by id.
- Part 2 counts a one-line rewrite as a failure.
- Part 3 counts SQL that SQLite's checker doesn't know (`::uuid`, `any($1)`, `now()`, `jsonb`) as if it said something about ownership.

**The numbers are too small for the lines drawn:**

| Result | 95% range (Wilson) |
|---|---|
| 12 of 120 (its "go", 10%) | 6% to 17% |
| 3 of 120 (under its 3% "no-go") | 1% to 7% |
| 4 of 40 | 4% to 23% |

The ranges overlap, and three tries at one task aren't independent, so the true ranges are wider. In part 2, "four of five" passes 34% of the time when the true rate is 60%, and fails 26% of the time when it is 80%.

**On SQLite?** Parts 1 and 2, yes: ownership doesn't depend on the dialect. Part 3's ownership half, yes, by hand. It says nothing about Postgres's size, soundness or upkeep.

**Cost:** 240 first answers. The project's own code-mode runs took about 50,000 to 77,000 tokens for a Claude first prompt, mostly the tool's own system prompt. That is millions of tokens of a subscription's allowance, not "a few cents". Cents is right only for a small model. The larger cost is writing the services, their hidden tests and a database primer.

### The test I would run

**Step 1. On paper, no model.** Fix a rule for choosing first, such as the 20 newest advisories of this kind with a public fix. For each, write the bad query and the fixed one, and give both to today's checker on SQLite.

- **Go:** at least 18 of 20 bad ones refused, *and* at least 16 of 20 fixed ones accepted as they are or after rewriting that one statement, with no `EveryOwner`.
- Also note how each project fixed it: a wrapper, a lint rule, row security, or one patched line.

**Step 2. One real app, on paper.** Take every table of one public app, Twenty first. Count the call sites that would need `EveryOwner`.

- **Go:** at most 15%. My number; no source for it.
- Separately, list the types and SQL that Cairn lacks. That sizes Postgres. It isn't a pass or a fail.

**Step 3. Models, only if both pass.** 40 *different* tasks, one try each, two models. Most add a feature to an existing service whose helpers look up by id. Three arms, all told the same about who owns what: plain TypeScript; TypeScript with a scoped wrapper and lint rule; Cairn.

- Run plain TypeScript first. If a model leaks in none of its 40, its true rate is probably under 9%: **stop.**
- **Go** only if Cairn beats the *wrapper* arm, on leaks or on exceptions needed, and passes within 10 points of it.
- **No-go** if the wrapper arm does as well.

Steps 1 and 2 cost no money and can be done now. They also test a claim decision 0129 makes without a measurement, that this is the most common hole. Repeat step 3 when Phase 9 is near, since models change.

**Before any build,** ask the question no test here answers, cheaply: could the check be used *without* Cairn, on SQL files a TypeScript project already has? The report's own lesson from Zig is that a tool for the code they have came first. I'm not recommending it as the phase. It competes with the tools in section 2 and still needs the Postgres dialect.

## 5. The order

**Right:** files, arguments and standard input before evals (+2.0 in the readiness report, no phase) [C]; keyed cryptography by Phase 8 (+2.0, no phase) [C]; streaming; the outside attack as an event. Dropping all five old phases. Python at a low chance.

**Underrated: a real application.** The report files the film recommender under "Phase 7's test program". Phase 7's card doesn't mention it [C]. The readiness report puts a real program that asks a model, with streaming, *first* on its list, +3.0 together, and scores that goal 2 of 5 [C]. It needs no outsider, it has one certain user, and it would show whether the owner rule, the agent and the database are bearable in daily use. It should have a named place before Phase 9, and I'd let it decide more than any survey.

**Second best, "work that waits":** agreed that it is Phase 7's to settle. Its survey support is a vendor's, and the claim that `uses` shows which tools can safely be promised "once" is the most distinctive idea in the report after the owner rule.

**Dropped too quickly:** code mode on Workers. The spike passed, it is where the project's first wedge lives, and it needs no new dialect. I have no evidence of demand for Cairn there either, so it stays a task.

**"No Phase 9", fairly:**

- *For:* no outside users (0 stars, 0 issues in the readiness report); two overfull phases ahead; decision 0096 was written because a hundred ideas had phases; a written phase attracts work.
- *Against:* waiting for a user on Postgres who can't start is circular, as the report says. A named question gives direction.
- *My answer:* no phase, one named question and its test. This is nearer to the earlier review than to this report.

## 6. Changes to make

1. Remove "nobody else ships it at compile time". Say what is different: refused by default, whole SQL, an owner that can't be forged, exceptions listed.
2. Add Twenty's fix, and the direct counterexample. Drop the Supabase figure as support.
3. Make "nothing planned after Phase 8" the default. Put the theme down as a question with its test, not as five milestones.
4. Replace the test with the one above.
5. If it is ever built: the fixed versions must compile, not only the bad ones fail; policies for the TypeScript left behind (M5) stop being the first thing dropped, since without them the app isn't protected; triggers, views, `search_path` and collations are refused or handled by name.
6. Give the real application a place in Phase 7, before the test's step 3.

## 7. Confidence

| Claim | How sure |
|---|---|
| Drop the five listed phases | 90% |
| Files, arguments, standard input before evals | 90% |
| "Nobody else checks this when compiling" is false | 95% |
| The narrower version of it is true | 65% |
| Cross-tenant reads are common in real products | 85% |
| Current models still make the mistake in grown code | 60% |
| Cairn beats TypeScript with a wrapper and lint rule by enough to matter | 20% |
| A team would add Cairn for this | 10% |
| Postgres is large to build, and a lasting cost to keep | 90% |
| No Phase 9 on the roadmap is better than this one today | 70% |

**Least sure of:** whether the counterexamples matter, since hardly anyone uses the direct one: that could mean no demand, or a poor tool. And whether Twenty is typical. It is one well-run team; most may never write the wrapper.
