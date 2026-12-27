# What would make the database a reason to pick Cairn

*An independent agent's report, 26 December 2026, kept as it was handed back. Nothing in it is decided or built.*

**Short answer:** make three things true that a TypeScript or Python library can't:
- a query that shows one customer another's rows doesn't compile;
- a person approves the *rows* an agent will change, not the call;
- slow work is saved together with the data that caused it.

**Do this first.** No program in the repository joins an agent to the database (I searched every `.crn` file and project). `build-site.py` also sets no size limit for one. My arithmetic, not a measurement: 141 KB (database loader) + 158 KB (smallest agent) − 39 KB (hello world) gives up to about 260 KB unpacked, against a 160 KB limit for AI programs. Write that example and measure it before adding anything.

"Ran" below means I tried it on Node 24.20 (SQLite 3.53.4) with tiny in-memory scripts, outside the project. All Cairn code is a sketch; nothing was compiled. Sizes and costs are my estimates.

## 1. The three that matter most

### A. Rows that belong to somebody

**What.** A migration says which column owns a table's rows. A statement on that table that isn't tied to an owner is a compile error, unless its function declares a separate, visible permission.

```sql
-- owned: orders.customer_id by Customer
```
```cairn
public opaque record Customer(long Id);   // only the sign-in file can make one

/// The caller's latest orders.
[Tool]
async Result<List<Order>, DbError> MyOrders(Customer who) uses Db.Read
    => await db.Query<Order>($"""
        select id, item, cents from orders
        where customer_id = {who} order by id desc limit 20
        """);
// Without the `where`: an error. An admin report says `uses Db.Everyone`.
```

**Who does it, and what they learned**
- [Xint.io](https://cybersecuritynews.com/what-434-ai-generated-vulnerabilities-reveal-about-secure-software-development/) examined 28 AI-coded apps. Authorization was 66 of 238 findings (28%) in the larger one, and injection barely appeared. Cairn has solved the smaller problem.
- [Snyk](https://snyk.io/blog/ai-coding-agents-broken-access-control/) explains why scanners miss it: the bug is a missing comparison, and nothing says which column marks ownership.
- Defaults decide the outcome. A missing rule *passes* in [InstantDB](https://www.instantdb.com/docs/permissions) and in [Convex's helper](https://stack.convex.dev/row-level-security). [Postgres](https://www.postgresql.org/docs/current/ddl-rowsecurity.html) denies, once row security is switched on.
- [UrFlow](https://adam.chlipala.net/papers/UrFlowOSDI10/) (2010) proved such rules at compile time with a theorem prover. So it is possible, but don't copy the prover.

**Why Cairn.** The threat model lists "which rows" as not claimed. The compiler has every statement, `opaque` already makes an identity that can't be forged, and `cairn why Db.Everyone` would list every exception. EF Core's filters can be [switched off in any query](https://learn.microsoft.com/en-us/ef/core/querying/filters).

**New against G-4** (the viewer comes from the host): that covers a tool's *parameter*, not the query. It is adopted but not built, and this needs its `context:`, so build them together.

**Cost.** Medium. Compiler only; nothing in the loader for the first cut. The engine could hold reads too: I ran an authorizer that allows a table only through a view tied to the viewer. Direct reads were refused and the index was still used.

**Main risk.** Sharing and teams don't fit one column. Allow one column plus one foreign-key hop, and send the rest to `Db.Everyone`. If most programs need that, the idea has failed. `Duplicate` can still reveal that another customer's row exists. A `Db` grant must not include `Db.Everyone`.

**How you'd know.** Have models write 20 multi-user endpoints with and without it, and count the missing owner checks that build. The target is none.

### B. Approve the rows, not the call

**What.** When an agent's tool needs a yes, the host runs it, records which rows changed, and undoes it. It then shows the rows. On yes, exactly those changes are applied, or none if a row has moved since.

```cairn
async bool Ask(ToolCall call) {
    foreach (change in call.Changes()) {
        Console.Print($"{change}");   // orders 1042: status "paid" -> "cancelled"
    }
    return await Yes();
}
```

**Who does it, and what they learned**
- [Anthropic](https://anthropic.com/engineering/claude-code-auto-mode) reports that people approve 93% of prompts and stop reading them. Decision 0125 has the same weakness: `CancelOrder {"id":"A-1042"}` doesn't say what will happen.
- [Dolt](https://www.dolthub.com/blog/2025-10-31-agentic-systems-need-version-control/) shows an agent's changes as a diff to accept or reject, and calls "pending" flags and shadow tables fragile. It needs its own database.

**Why Cairn.** Only a tool whose `uses` stays within `Db`, `Clock`, `Random` and `Env` can be rehearsed honestly, and the compiler knows which those are. A library can't tell whether a function also sent an email.

**New against `db.Preview`** (adopted, not built; it gives a count): Node already ships SQLite's [change recorder](https://nodejs.org/docs/latest-v24.x/api/sqlite.html). I ran an update plus a cascading delete, which made 143 bytes of changes. It was undone, then applied to an unchanged copy, and refused when a row had changed. Recording took 20,000 inserts from about 19 to 28 ms. No transaction stays open while a person thinks.

**Cost.** Medium. Database process, `Std.Agents`, and perhaps 2–4 KB of loader, only for programs with both parts. `ToolCall` may gain a method under the promises.

**Main risk.** The recorder silently skips tables without a primary key (I ran this). Refuse to rehearse a tool that writes one, or the preview lies.

**How you'd know.** Plant wrong changes among 30 approvals and compare how many people catch with and without rows. If there's no difference, don't ship it.

### C. Jobs saved with the data

**What.** "Do this later" is a row written in the same transaction as the data, so both exist or neither does. It survives a restart.

```cairn
/// Reads a letter and writes down what it asks for.
[Job(tries: 5)]
async Result<void, JobError> ReadLetter(long letter) uses Db, Llm, Agent { ... }

async Result<long, DbError> Keep(Db tx, string text) uses Db {
    let saved = (await tx.Query<LetterId>($"insert into letters (text) values ({text}) returning id"))?;
    (await tx.Later(ReadLetter, saved[0].Id))?;
    return Ok(saved[0].Id);
}
```

**Who does it, and what they learned**
- [River](https://riverqueue.com/docs/transactional-enqueueing): queueing after the commit loses jobs, and before it runs jobs whose data isn't there.
- [Absurd](https://lucumr.pocoo.org/2026/4/4/absurd-in-production.md): five months in production on plain Postgres tables. Its TypeScript library is about 1,400 lines, against roughly 170,000 for Temporal's Python one, and agent loops fit it well.
- [Obelisk](https://obeli.sk/blog/sqlite-is-all-you-need-for-durable-workflows/) argues SQLite is enough for agents.
- [Solid Queue](https://github.com/rails/solid_queue) doesn't retry a job whose worker died, since the job may have killed it. It also warns that sharing the app's transaction makes it hard to move the queue out later.

**Why Cairn.** The guide already says never to ask a model inside a transaction; this is the missing answer. `uses` separates a job that only touches the database, which can finish and be marked done in one transaction, from one that sends something and might send twice. The second should have to say so. [DBOS](https://docs.dbos.dev/architecture) leaves that to the author.

**New against D-13 and durable runs:** build retried jobs now, *without* replay or resuming halfway.

**Cost.** Medium to large. The loop can be Cairn, as the agent's is, with perhaps 3–5 KB of loader for waking and claiming.

**Main risk.** It grows into a workflow engine. Leave out schedules, priorities and dashboards.

**How you'd know.** Kill the process at random 1,000 times; every letter ends with exactly one result.

## 2. Smaller ones

1. **Every query's plan (days; no loader).** `cairn db plans` asks real SQLite how it would run each statement and warns on full scans. [sqlc](https://docs.sqlc.dev/en/latest/howto/vet.html) documents this only for Postgres and MySQL, with a live database. Warn, never fail: SQLite says [the wording may change](https://sqlite.org/eqp.html), and an empty test database has no statistics. **Best value here.**
2. **Backups as a command (days; no loader).** The guide has people write `backup.mjs`; make it `cairn db backup`. Then test a [Litestream](https://fly.io/blog/litestream-v050-is-here/) recipe, which restores to any moment. Its [advice on checkpoints](https://litestream.io/tips/) may clash with Cairn's processes, so promise nothing before a test.
3. **"Will the running version survive this?" (days to a week).** [Strong Migrations](https://github.com/ankane/strong_migrations) and [Atlas](https://atlasgo.io/lint/analyzers) judge the kind of change without knowing your queries. An old Cairn module carries its statements, so `migrate` can try each on the new tables. That could end "stop it first" for safe changes.
4. **Search by words (medium).** [FTS5](https://sqlite.org/fts5.html) is in Node's SQLite, and `eva` found `Éva`, a documented gap. Raw user text breaks it: `what's`, `a-1042` and `pan OR` all failed. A typed value that quotes itself is Cairn's kind of fix. The hard part is keeping the index in step, since Cairn refuses triggers.
5. **Live answers (medium; 1–2 KB).** `db.Watch<T>(sql)` gives rows again when a table it reads changes. [Convex](https://docs.convex.dev/realtime) tracks this while running; Cairn knows each statement's tables already. Wait until someone asks.
6. **Change the vector plan.** [sqlite-vec](https://github.com/asg017/sqlite-vec/releases) has no stable release after v0.1.9, and SQLite's own [vec1](https://sqlite.org/forum/info/a09b103d9d41ed25a357a42aa22ca32a93d4a5fb9b10eb40ab3e14cde508e8f1) isn't 1.0. A plain distance function with no extension scanned 10,000 vectors of 1,536 numbers in 110–150 ms. That's enough to start, once `Bytes` columns exist.

**Order:** the agent-and-database example, then 1 and 2, then A, B and C.

## 3. What not to do

- **A tool that runs SQL a model wrote.** The reference Postgres MCP server's read-only mode was [escaped with a `COMMIT`](https://securitylabs.datadoghq.com/articles/mcp-vulnerability-case-study-SQL-injection-in-the-postgresql-mcp-server/). A support ticket could make a developer's assistant [leak private tables](https://generalanalysis.com/blog/supabase-mcp-blog) through Supabase's. [Neon](https://neon.com/docs/ai/neon-mcp-server) says its own is for development only. Cairn's numbered statements are the better answer, and worth advertising.
- **A sync engine or offline-first data.** It needs a browser database, conflict rules and far more code than the budget allows. [Zero](https://zero.rocicorp.dev/docs/auth) has no built-in permission system and leaves checks to your code, which is the gap A closes.
- **A general policy language.** Convex's CTO says most Convex apps don't need row rules, because data is reached only through server functions. One owner column is the useful part.
- **Branches and merges like Dolt's.** `Fork` (adopted) and B cover it.
- **Cloudflare's databases yet.** [Durable Objects](https://developers.cloudflare.com/durable-objects/api/sqlite-storage-api/) refuse `SAVEPOINT`, lose precision on large integers and document no read-only mode. "The engine enforces `Db.Read`" would be untrue there.
- **Postgres now.** I'm least sure of this one: teams already on it won't pick Cairn until it exists. But it means a second dialect, a driver and connection handling, and A and C can be proved without it. Start when a real user asks.

## 4. What I couldn't verify

- The size of a program with both an agent and a database, and every size I estimated.
- Whether showing rows makes people catch more mistakes. I found no study.
- Whether vec1 now ships inside SQLite: a forum post says so, but the part of the release notes I read doesn't mention it.
- DBOS's SQLite support: a search summary says it is the default, but the page wouldn't load.
- UrFlow's limits: I read only the abstract, since the PDF wasn't readable.
- Litestream beside Cairn's processes, and the change recorder under Cairn's real authorizer. A permissive one worked.
- Xint's figures come from its researcher's article, not a full paper.

## 5. Sources

All read 26 December 2026, through a tool that summarises pages, so check wording before quoting. Nothing above rests on memory alone.

| Used for | Sources (linked above) |
|---|---|
| A | Xint.io (22 Jul 2026), Snyk (1 Oct 2026), InstantDB, Convex, PostgreSQL docs, UrFlow abstract, EF Core (updated 24 Jun 2026) |
| B | Anthropic (25 Mar 2026), DoltHub (31 Oct 2025), Node 24 `node:sqlite` docs, [SQLite sessions](https://sqlite.org/sessionintro.html) |
| C | River, Absurd (4 Apr 2026), Obelisk (29 May 2026), Solid Queue, DBOS architecture |
| Smaller ones | sqlc vet, SQLite query plans, FTS5, Litestream v0.5 and tips, Strong Migrations, Atlas, Convex realtime, sqlite-vec releases, SQLite forum (Jul–Oct 2026), [SQLite changes](https://sqlite.org/changes.html) |
| What not to do | Datadog (2025), General Analysis (8 Jul 2025), Neon, Zero, Cloudflare |
| The project | `spec/08`, `spec/05`, `docs/database.md`, decisions 0043, 0045, 0067, 0072, 0101, 0113, 0120, 0121, 0123, 0125, `promises.md`, `threat-model.md`, `phase-6.md`, the database plan, the research index |

Nothing in the project was changed.
