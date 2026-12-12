# Research K: breadcrumbs

- Date: 2026-12-11
- By: an independent research agent, read-only, asked by the maintainer
- Asked: research and brainstorm a breadcrumbs feature like Angular's, or one from a framework or language that does it better, or Cairn's own equivalent of it
- Status of each proposal: [README.md](README.md)

This is the agent's report as it was handed back, unedited except for one escape lost on the way: Next.js's advice for JSON-LD is to replace `<` with `\u003c`, which arrived as "`<` with `<`". It is a model's output: its sources were found by the agent and are marked by it as read, seen in search results, or from memory. Two of its side findings were checked against the compiler the day it came back, and held: a record field named after its own type, `record Line(Product Product, int Qty)`, hides `Product`'s constructor inside `Line`'s methods (C0207, with no fix), and `Some(Home())` returned as a `Place?` is C0301 when built, though it checks.

---

# Research K: breadcrumbs

- Date: 2026-12-11
- By: an independent research agent, read-only, asked by the maintainer
- Asked: research and brainstorm a breadcrumbs feature like Angular's, or one from a framework or language that does it better, or Cairn's own equivalent of it.

## What I read in the repository

- `AGENTS.md`, `spec/README.md`, and chapters 3 (permissions), 4 (async), 5 (AI) and 7 (runtime). Chapter 7's Logs section was read twice, because it changed on disk while I worked. I searched chapter 2 for `From<T>`, `MapErr` and panics.
- `docs/stdlib.md`, read twice for the same reason, and `docs/phase-4.md` (the plan and the M1 to M8 status).
- `docs/roadmap.html`: the Phase 4 to 13 cards, plus searches for framework, `Http.Serve`, `Std.Dom`, Page, routes, Zig and "error return traces".
- Decisions 0001, 0007, 0016, 0032, 0044, 0045, 0065, 0067, 0068, 0072, 0073 and 0074.
- `docs/research/README.md` in full, and report I (`2026-12-08-logging.md`) in full. I searched report A for its S18 and M9 rows.
- In the compiler: `CairnPanic`, `makeLogs` and `run()` in `crates/cairn-compiler/src/codegen/loader.mjs`; `crates/cairn-compiler/src/check/log.rs` in full; the head of `codegen/logs.rs`; `tests/corpus/run/log-records.crn`; the `documentSymbol` handling in `crates/cairn/src/lsp.rs`.
- `docs/audits/README.md`, for the observability row of the readiness scale.

What Cairn has today, from those files and from running the compiler (see Claims tested):

- **The word appears nowhere.** "breadcrumb" and "crumb" occur nowhere in `spec/`, `docs/`, `crates/` or `site/index.html`.
- **Navigation: nothing, on purpose.**
  - There is no router and no UI. `Http.Serve` is still to be built in milestone 6.
  - The framework comes after v0.1, in its own repository (decision 0044). UI with signals is Phase 10.
  - The name `Page` is already taken by `Page<T>`, a page of results (decision 0072).
- **Logs are partly built (decision 0073).**
  - Built in milestone 6: `Log.Debug`, `Info`, `Warn` and `Error`; checked templates (C0296, C0297); the `cairn.logs` table; host sinks; levels; escapes; limits; sampling.
  - Milestone 7 brings `Log.With`, request ids and trace context, the panic as one `FATAL` record, and `--emit logs`.
  - A log call asks the host `log_on(k)` before working out any value. So a level that is off costs one call and evaluates nothing (`codegen/logs.rs`).
- **A crash carries nothing of what came before it.** In a program that logs and then panics:
  - the `INFO` record goes to stderr as JSON;
  - the `DEBUG` record just before it is never made;
  - the panic is three lines of text, with no id joining it to the record.
- **Planned, and close to this topic:**
  - OpenTelemetry spans for every capability call (decision 0045, item 7, Phase 5).
  - Record and replay, off unless asked for, because traces hold secrets (decision 0016).
  - Error return traces "from Zig" in Phase 5. These are on the roadmap only, with no decision record.
  - A canonical line per request (I-9) and an audit stream (I-12).
  - Manager tickets that keep the run's recording (Phase 7).
  - When context is cleared, each cleared tool result is replaced by one line saying which call it was (decision 0054).
- **Editor breadcrumbs already work.** `cairn lsp` returns nested document symbols. That VS Code builds its breadcrumb bar from them is [memory].
- **The line, and what runs today.** "Your model writes" is measured by the Phase 3 benchmark. "Your product can safely run" waits for Phase 5's enforced grants. `uses` is checked by the compiler since milestone 6.

## Source key

- **[read]**: I opened the page and read it.
- **[search]**: I saw it only in search-result summaries.
- **[memory]**: from memory, not checked this session.

## The state of the art, in one page

### 1. Navigation breadcrumbs ("Home > Billing > Invoice 42")

**Where the crumb comes from:**

- **Angular.**
  - A route has a `title`, static or a `ResolveFn`, and static `data` [read](https://angular.dev/guide/routing/define-routes).
  - The docs mention breadcrumbs only as an example of what a custom `TitleStrategy` can format [read].
  - `paramsInheritanceStrategy` now defaults to `'always'`, so a route inherits all its parents' parameters [read](https://angular.dev/api/router/ExtraOptions).
  - Libraries fill the gap. xng-breadcrumb (246 stars) builds labels from route config and changes them at run time with `BreadcrumbService.set()` [read](https://github.com/udayvunnam/xng-breadcrumb).
- **React Router and Remix.**
  - A route exports an arbitrary `handle`, and the root collects `useMatches()` and calls each `handle.breadcrumb(match)` [read](https://reactrouter.com/how-to/using-handle).
  - The page shows no type for `handle`. Loader data reaches the crumb through `match.data` [read]. Remix's guide is the same [search](https://v2.remix.run/docs/guides/breadcrumbs).
- **TanStack Router** is the typed version.
  - `staticData` is typed by augmenting `StaticDataRouteOption`. "Once you declare a required property, routes must provide it" [read](https://tanstack.com/router/latest/docs/framework/react/guide/static-route-data).
  - Context returned by `beforeLoad` merges down the tree, and each route's own context is kept "making it possible to attach breadcrumbs" [read](https://tanstack.com/router/latest/docs/framework/react/guide/router-context).
- **Next.js App Router.** `useSelectedLayoutSegments` is a client hook "useful for creating UI ... such as breadcrumbs".
  - It returns raw segments, route groups included.
  - A catch-all comes back as one joined string.
  - It suspends on a dynamic parameter not known at build time [read](https://nextjs.org/docs/app/api-reference/functions/use-selected-layout-segments).
- **SvelteKit.** A layout reads `page.data`, which a child's `load` fills; when keys collide, "the last one 'wins'" [read](https://svelte.dev/docs/kit/load).
- **Nuxt.**
  - nuxt-seo's `useBreadcrumbItems` builds crumbs from the path. It shows every segment, even one with no page, unless `hideNonExisting` is set.
  - Labels are overridden by position, i18n keys are `breadcrumb.items.{routeName}.label`, and it emits `BreadcrumbList` [read](https://nuxtseo.com/docs/seo-utils/api/breadcrumbs).
- **ASP.NET Web Forms.** `SiteMapPath` reads `Web.sitemap`: "If you use it on a page that is not represented in your site map, it will not be displayed" [read](https://learn.microsoft.com/en-us/dotnet/api/system.web.ui.webcontrols.sitemappath).
- **MvcSiteMapProvider.** You must preserve the route parameters of every ancestor node, or the URL is built wrong. A misspelt route value hides the crumbs [search](https://github.com/maartenba/MvcSiteMapProvider/wiki/Routing-Basics).
- **Rails.**
  - gretel keeps crumbs in `config/breadcrumbs.rb` (`crumb :issue do |issue| link ...; parent :issues end`), selected from the view. It has `aria_current` and JSON-LD options [read](https://github.com/kzkn/gretel).
  - breadcrumbs_on_rails adds them with `add_breadcrumb` in controllers. It shows no ARIA or schema.org support [read](https://github.com/weppos/breadcrumbs_on_rails).
- **Django.** django-view-breadcrumbs gives mixins per generic view (`ListBreadcrumbMixin`, `DetailBreadcrumbMixin`) [search](https://pypi.org/project/django-view-breadcrumbs).
- **Phoenix.** Nothing built in [search]. Verified routes are the typed precedent: "Unmatched routes will issue compiler warnings" [read](https://phoenix.hexdocs.pm/Phoenix.VerifiedRoutes.html).

**Accessibility.** The WAI-ARIA pattern puts the trail in a `nav` landmark labelled with `aria-label` or `aria-labelledby`, with `aria-current="page"` on the current page's link. There is no keyboard behaviour [read](https://www.w3.org/WAI/ARIA/apg/patterns/breadcrumb/).

**Search engines.** Google's `BreadcrumbList` rules [read](https://developers.google.com/search/docs/appearance/structured-data/breadcrumb):

- at least two `ListItem`s, each with a `position` and a `name`;
- `item` may be left off the last one;
- "We recommend providing breadcrumbs that represent a typical user path", not the URL;
- several trails are allowed;
- the feature is "available on desktop".

Since January 2025, Google no longer shows breadcrumbs in mobile results [search](https://developers.google.com/search/blog/2025/01/simplifying-breadcrumbs). JSON-LD in a `<script>` tag is an XSS sink: Next.js says to replace `<` with `\u003c` [read](https://nextjs.org/docs/app/guides/json-ld).

**What goes wrong:**

- **Crumbs that need data.** Angular's resolvers and `match.data` are untyped.
- **Duplicates.** An empty-path parent's crumb is inherited by its children [search](https://www.npmjs.com/package/ngx-simple-breadcrumb).
- **Lost parent parameters** (MvcSiteMapProvider).
- **Crumbs that silently vanish** (`SiteMapPath`).
- **Segments that aren't labels** (Next.js, Nuxt).
- **i18n keys checked only at run time.**
- **Config kept apart from the routes it shadows** (gretel, sitemaps).

### 2. Diagnostic breadcrumbs (the trail attached to a crash)

- **Sentry.**
  - "A trail of events that happened before an issue". Browser SDKs record clicks and key presses, XHR and fetch, console calls and navigation automatically [read](https://docs.sentry.io/platforms/javascript/enriching-events/breadcrumbs/).
  - A crumb has `type`, `category`, `message`, `level`, `timestamp` and `data`. The types are `default`, `debug`, `error`, `navigation`, `http`, `info`, `query`, `transaction`, `ui` and `user`, and crumbs "keep their order in the way they were added" [read](https://develop.sentry.dev/sdk/data-model/event-payloads/breadcrumbs/).
  - `maxBreadcrumbs` defaults to 100, in both the JavaScript and Python SDKs [read](https://docs.sentry.io/platforms/javascript/configuration/options/) [read](https://docs.sentry.io/platforms/python/configuration/options/).
  - `beforeBreadcrumb` can change a crumb, or drop it by returning nothing [read].
- **Bugsnag.**
  - "A configurable number of breadcrumbs are attached to each error report". `onBreadcrumb` returning `false` drops one [read](https://docs.bugsnag.com/platforms/javascript/customizing-breadcrumbs/).
  - 25 kept by default, up to 100. The automatic browser types are error, log, navigation, request and user [search].
- **Crashlytics.**
  - Crumbs come from Google Analytics events.
  - Custom logs are capped at 64 kB, and the oldest are deleted [search](https://firebase.google.com/docs/crashlytics/android/customize-crash-reports).
  - On Apple platforms, later logging can rotate out the logs an error needed before the report is sent [search].
- **Datadog RUM.** It names a clicked element from `data-dd-action-name`, then `label`, `placeholder` or `aria-label`, and "the inner text" otherwise. Private data "might be included", and action-name privacy wasn't on by default in SDKs v5 and v6 [read](https://docs.datadoghq.com/real_user_monitoring/browser/tracking_user_actions/). Replay snippets show 15 s before and after an error (Preview) [search](https://docs.datadoghq.com/error_tracking/frontend/replay_errors/).
- **The same idea in standard libraries.**
  - .NET 9 log buffering keeps records in "temporary circular buffers in process memory", drops the oldest, and emits them only on `Flush()`. A per-request buffer is disposed when the request ends.
  - Its stated limitations: the order isn't guaranteed, and the trace and span ids and the message template are empty when flushed [read](https://learn.microsoft.com/en-us/dotnet/core/extensions/log-buffering).
  - Go 1.25's flight recorder "lets you collect a trace of the last few seconds of execution", bounded by `MaxBytes` and written with `WriteTo` when something goes wrong [read](https://go.dev/blog/flight-recorder).
  - The Collector's tail sampling decides after a trace completes, with a policy on `status_code` [search](https://pkg.go.dev/github.com/open-telemetry/opentelemetry-collector-contrib/processor/tailsamplingprocessor).
- **OpenTelemetry is deprecating span events.**
  - `Span.AddEvent` and `RecordException` give way to log-based events: "New code should write events as logs that are correlated with the current span" [read](https://opentelemetry.io/blog/2026/deprecating-span-events/).
  - Search results date the post 17 March 2026 [search].
- **Language-level trails.**
  - **Zig's error return traces** show "all the points in the code that an error was returned to the calling function". They are not a stack trace. They are on by default in Debug, off in every Release mode, and cost one write when no error happens plus a ring of N addresses, `index = (index + 1) % N` [read](https://ziglang.org/documentation/0.15.2/#Error-Return-Traces).
  - **anyhow's `context`** wraps with a message and prints a "Caused by:" chain [read](https://docs.rs/anyhow/latest/anyhow/trait.Context.html). eyre is its fork with pluggable reports [memory].
  - **tracing-error's `SpanTrace`** captures the current spans when an error is made [read](https://docs.rs/tracing-error/latest/tracing_error/).
  - **Go's `%w`** makes a chain for `errors.Is` and `As`, and "wrapping an error makes that error part of your API" [read](https://go.dev/blog/go1.13-errors).
  - **Java's** "chained exception facility" (`getCause`, "Caused by:") and suppressed exceptions [read](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/lang/Throwable.html).
- **Privacy and size.**
  - Sentry: "Most SDKs will add the HTTP query string and fragment as a data attribute to the breadcrumb, which may need to be scrubbed", and of log statements picked up as crumbs, "Do not log PII" [read](https://docs.sentry.io/platforms/javascript/data-management/sensitive-data/).
  - Every product bounds the buffer: Sentry 100, Bugsnag 25 by default, Crashlytics 64 kB, Go `MaxBytes`.

### 3. An agent's trail (model calls, tool calls, approvals)

- **OpenTelemetry's GenAI conventions** (now in their own repository, status "Development") [read](https://github.com/open-telemetry/semantic-conventions-genai/blob/main/docs/gen-ai/gen-ai-agent-spans.md):
  - the operations are `create_agent`, `invoke_agent`, `invoke_workflow` and `plan`, with tool execution in a separate document;
  - `gen_ai.agent.name` must be low-cardinality;
  - `gen_ai.conversation.id` is set only from a real id, never a generated one;
  - input and output messages, system instructions and tool definitions are opt-in, because they are likely to hold sensitive data.
- **OpenAI's Agents SDK** [read](https://openai.github.io/openai-agents-python/tracing/):
  - it traces runs, generations, function tools, guardrails and handoffs by default, and sends them to OpenAI's backend by default;
  - "By default, `trace_include_sensitive_data` is `True`";
  - tracing is unavailable to Zero Data Retention organisations.
- **LangSmith** keeps a run tree [read](https://docs.langchain.com/langsmith/run-data-format):
  - `trace_id`, `parent_run_id`, `dotted_order`;
  - `run_type` of `chain`, `llm`, `tool` and so on;
  - full `inputs` and `outputs`, which `LANGSMITH_HIDE_INPUTS` and `HIDE_OUTPUTS` can blank [search](https://docs.langchain.com/langsmith/mask-inputs-outputs).
- **Sentry's agent monitoring** "always send[s] metadata, such as model names, token counts, tool names, and execution times", and collects prompts, replies, tool arguments and results by default unless `dataCollection` turns them off [read](https://docs.sentry.io/product/insights/agents/privacy). Its spans are `gen_ai.invoke_agent` over `gen_ai.chat` and `gen_ai.execute_tool` [search].

All four put the trail in a vendor's dashboard. None hands it to the program or to a coding agent at the point of failure. Two of the four collect content by default.

### Which meaning gives Cairn more

**Meanings 2 and 3, and in Cairn they are one mechanism.**

- Every effect already passes through the host, so the host can keep the trail with no instrumentation and no patching.
- Logs have templates fixed when compiling, so a crumb can carry the text of an event without any value in it. That is something Sentry and Datadog can't do.
- The agent loop is the standard library's, so its steps can be a typed value.

**Navigation gives Cairn little before the framework.** Its one advantage then, typed routes, is what TanStack Router and Phoenix already show.

## Ranked proposals, strongest first

### 1. A trail the host keeps for each request, carried by the failure

- **The idea.**
  - Sentry's and Bugsnag's crumbs: a bounded ring of recent events, attached to the error report [read].
  - .NET's per-request buffer, flushed on error [read], and Go's flight recorder [read].
- **The weakness elsewhere.**
  - Automatic crumbs come from patching the platform, so they carry whatever they see: query strings, console text, an element's inner text [read].
  - A crumb filter is code run on telemetry, in the program.
  - .NET's buffer loses the trace ids and the template on flush [read].
- **The gap in Cairn.**
  - In the test below, the `DEBUG` record before a panic was never made.
  - The `INFO` record and the panic are separate texts with nothing joining them.
  - From milestone 7, records will share a `trace_id`. But at the default level the lines before a failure mostly aren't written, and an event past 100 a second is sampled.
- **In Cairn** (loader, then the capability layer). The program writes nothing.
  - **The host keeps a ring of crumbs for each root**: a request, a test, the entry file's statements, or a call the host made into the program.
    - Chapter 4's owner tree says which root every task belongs to, so a task's crumbs join its request's.
    - With an instance per request in flight (decision 0072), no crumb of one request can reach another's report.
  - **Every `Log` call leaves a crumb, written or not.**
    - `log_on(k)` already crosses to the host for every call before any value is worked out, so the host notes the event number and the time there.
    - A disabled `Debug` costs one ring write and evaluates nothing, so decision 0073's "cheap when off" holds.
    - A written crumb carries its record's `seq`, which joins the two.
  - **Every capability call leaves a crumb, made by its binding:**
    - `Http`: method, server address, status, duration;
    - `Db` and `Kv` (Phase 5): statement kind and table from the checked SQL, rows, duration;
    - `Llm` and tools (Phase 6): model, tokens, stop reason; tool name, effect, outcome;
    - grants refused, budgets exceeded, approvals asked.
  - **A crumb holds only strings the compiler or the configuration wrote, and numbers.** That means a template, a function's name, a case's name, a model's name, a table's name. It never holds a value, a path, a query string, a prompt or a reply.
    - So it carries no user data by construction, and needs no hook to scrub it.
    - Every crumb a program can leave is known when it is built: the `--emit logs` catalogue (I-10) plus its capabilities.
    - One limit: before Phase 5's scoped grants, the server address is the one the program asked for. A service with a subdomain per tenant would name the tenant. After Phase 5 it can be the grant's host.
  - **A failure carries the ring as `cairn.crumbs`** on:
    - the panic's `FATAL` record (milestone 7, I-7);
    - the canonical line (I-9) of a request answered with a 5xx or cut off;
    - the record of an `Err` that ends a program at its root;
    - a failed test's report in `cairn test` and `cairn mcp` (I-13);
    - an agent's failed run (proposal 2).

    It is not on every `Log.Error` by default.
  - **The ring lives in the host, never in the module.**
    - A panicked instance is finished (chapter 4), so the trail has to outlive it.
    - The program can't read its own crumbs, so `Log` still uses nothing and replay is unchanged.
  - **Exported, each crumb is a log-based event correlated to the trace**, not a span event, which OpenTelemetry is deprecating [read].
  - **One knob:** `[log] crumbs = 50`, or 0 for none. There is no filter written in Cairn.
- **Tested today.** This program checks and runs. Its trail is lost:

  ```cairn
  record Order(string Id, int Cents);

  int Charge(Order order) {
      Log.Debug($"looking up {order.Id}");
      Log.Info($"charging {order.Id} for {order.Cents}");
      let parts = [1, 2, 3];
      return parts[order.Cents];
  }

  Console.Print(Charge(Order("A-1", 7)));
  ```

  With this proposal, its panic would be one record (proposed output; inside a request it would also carry `trace_id` and a request crumb):

  ```json
  {"timestamp":"2026-12-11T10:15:30.412Z","level":"FATAL","message":"index 7 is out of range for a list of 3","event":"panic","logger":{"name":"cairn.host"},"error":{"kind":"panic","message":"index 7 is out of range for a list of 3","stack":"at Charge (crash.crn:8:12)\nat main (crash.crn:11:15)"},"cairn":{"crumbs":[{"t":0,"kind":"log","level":"DEBUG","event":"looking up {order.id}","written":false},{"t":0,"kind":"log","level":"INFO","event":"charging {order.id} for {order.cents}","seq":1}]},"seq":2}
  ```

  `t` is milliseconds since the root started. On Cloudflare Workers the clock moves only after I/O (report I), so the order is the ring's.
- **Cost:** small.
  - A ring in `makeLogs`, one push in `log_on`, one in each binding, and attaching it in the panic path milestone 7 writes anyway.
  - Entries are fixed-size, N per request in flight. Decision 0064's server benchmark measures the memory.
  - The code sits in the loader only when the module imports logs or a capability (decision 0048), within decision 0007's budget.
- **Phase:**
  - log crumbs with milestone 7's panic record;
  - `Http`'s crumbs with `Std.Http` (milestone 6, or 7 if 6 has closed);
  - `Db`, `Kv`, grants and budgets in Phase 5;
  - `Llm` and tools in Phase 6.
- **Risks.**
  - Metadata can still be sensitive: which hosts were called, and when.
  - 50 crumbs are about 5 to 8 KB of JSON. That is within Datadog's recommended 25 KB per log (report I), but the exact cap is set when built.
- **The line.**
  - *Can safely run*: an operator sees what led to a crash without raising levels, recording traffic or storing user data.
  - *Your model writes*: there is nothing to write, so a model can't forget it, and a coding agent sees a failing test's trail in `cairn mcp`.

### 2. An agent's run keeps its steps, as a typed value with no content

- **The idea.**
  - OpenTelemetry's `invoke_agent` and tool spans, with content opt-in [read].
  - The run trees of the OpenAI Agents SDK and LangSmith [read].
- **The weakness elsewhere.**
  - The trail lives in a vendor's dashboard.
  - Content is on by default in the OpenAI SDK and Sentry [read].
  - Neither the program nor a coding agent gets the trail where the run failed.
- **The gap in Cairn.**
  - `Agent.Run<T>` ends in `Err(AgentError.StepLimit)` or `Err(AgentError.Model(e))` (chapter 5). It says that the run stopped, not what it did.
  - Spans (decision 0045) say it, but to a collector.
  - The trace says it only when recording is on.
- **In Cairn** (`Std.Ai`, Phase 6):
  - **`agent.Steps` and `chat.Steps`**, a `List<Step>` bounded by `maxSteps`: one step per model call and per tool call, plus approvals, cleared results, compaction and budget events.
  - **Every string in a step is a name** the compiler or the configuration wrote. A step has no prompt, reply, argument or result text.

    ```cairn
    enum Effect { Reads, Writes, CannotBeUndone }
    enum Outcome { Done, Failed(string Kind), Refused(string Why), Cut(int Tokens) }
    enum Step {
        Model(string Model, int InputTokens, int OutputTokens, string Stop),
        Tool(string Name, Effect Effect, Outcome Outcome),
        Approval(string Tool, bool Approved),
        Cleared(int Results),
    }
    ```

    `Failed` holds an error's case name only, as `error.kind` does. `Refused`'s reason is the host's own text.
  - **Used where the run failed:**

    ```cairn
    let agent = Agent(instructions: "Resolve the customer's request.", maxSteps: 8);
    let outcome = await agent.Run<Resolution>(ticket.Text);
    if (outcome is Err(e)) {
        let steps = agent.Steps;
        Log.Warn($"the support agent gave up on {ticket.Id}: {steps}", error: e);
    }
    ```

    These types, and a `Warn` record holding a `List<Step>`, check and run today as ordinary declarations. The record writes each step as a structured object with its `kind`. `Agent`, `Run` and `Steps` are Phase 6. The snippet passes `cairn check` today only because `Agent`'s members aren't typed yet (see Claims tested).
  - **The failure carries it:** an agent's `Err` that reaches a record, a root or a 5xx brings its steps in `cairn.crumbs` (proposal 1).
  - **Exported with the GenAI names**: `gen_ai.operation.name`, `gen_ai.tool.name`, `gen_ai.usage.*`.
  - **`cairn mcp`'s `test` and eval output show a failing row's steps.** "Step 4: `RefundOrder` refused, needs approval" is the index report A's M9 (`trace` tool, still to validate) would answer questions against.
  - **`Manager.Approve` and `Extend` are handed the steps**, so the stronger model or the person sees what the agent did before it asked.
  - **A step's position is its entry in Phase 5's trace format**, so when recording is on, step 4 leads to the full content.
- **Cost:** small, in the agent loop: one enum and one property.
- **Phase:** 6. Phase 5's trace format reserves the step numbering.
- **Risks.**
  - More public surface in `Std.Ai`. Names and cases are settled in Phase 6's design.
  - The trail grows only to `maxSteps`.
- **The line.**
  - *Your model writes*: a coding agent learns why an eval row failed in one answer.
  - *Can safely run*: a trail with no content can go wherever logs go, unlike the OpenAI SDK's default.

### 3. Keep the whole trace of a request that failed, and only those

- **The idea.**
  - Tail sampling: keep a trace after seeing how it ended [search].
  - Go's flight recorder [read], and .NET's per-request buffer [read].
- **What only Cairn can do with it.** A Cairn trace is not a picture of the run, it is the run: `cairn replay` reproduces it exactly, with no network or model calls (decision 0016).
- **The gap in Cairn.** Recording is all or nothing, and off by default. A failure seen once in production can't be replayed unless everything was being recorded.
- **In Cairn** (host, the Phase 5 recording layer):

  ```toml
  [trace]
  keep = "failed"   # "none" (the default) or "failed"; `cairn run --record` still keeps everything
  max = "8 MB"      # a request past this keeps only its crumbs, and says so
  ```

  - **The host records each request in memory as it runs.** It drops the recording when the request succeeds, and writes it when the request fails:
    - sealed with the host's key (decision 0068, F-1);
    - with the secrets it handed out scrubbed (F-9);
    - named by the trace id, which the `FATAL` record or canonical line names.
  - **`cairn replay <file>`** reproduces the failure. Shadow replay with `--live Llm` tries a fix on it (Phase 7). Report A's S18 (still to validate) would turn it into an eval case.
  - **It is the host's setting, never the program's**, overridden from the host's environment (`CAIRN_TRACE_KEEP`). Recording stays opt-in, as decision 0016 requires.
- **Cost:** medium. It is the Phase 5 recorder, plus memory per request in flight (model replies can be large), a cap, and a store with a retention limit. Decision 0064's benchmark measures it.
- **Phase:** 5.
- **Risks.**
  - It stores user data (prompts, rows, replies) on disk exactly when things fail. That is why it is off by default, sealed and time-limited.
  - Decision 0073 has `[Personal]` values masked in "every log record, span and trace". A masked value breaks exact replay. Either kept traces hold the data, encrypted at rest, or they replay only up to the first masked value. This needs deciding in Phase 5.
- **The line.** It answers the second of decision 0032's three problems, reproducing what an agent did, for the failures that matter, without recording everything.

### 4. An error return trace that starts at the call that failed

- **The idea.**
  - Zig's error return traces [read].
  - Java's cause chain [read], Go's `%w` [read], anyhow's "Caused by:" [read].
- **What Cairn has.** The roadmap has error return traces for Phase 5: an `Err` carries the `?` sites it passed through, in tests and debug builds, and release builds leave them out. There is no decision record yet. Report I already routes them into `error.stack`.
- **The refinement:**
  - **The trail starts at the capability call that made the `Err`**, when one did: the binding marks it with its crumb (proposal 1).
  - **A `From` conversion at `?` (chapter 2's `extend AppError : From<ParseError>`) and a `MapErr` each add a step naming both types.** That is Java's chain without a cause object, and Go's wrapping without making the inner error part of the type.
  - **It holds places and type names only, never values.**
  - **Release builds keep leaving it out**, as Zig does. Proposal 1's crumbs show the origin call there.

  ```text
  error: Payment(Declined(Reason: "card_declined"))
    began at  Http.Post to api.stripe.com, 402    src/billing/stripe.crn:31:20
    ?         in Charge                           src/billing/charge.crn:14:47
    MapErr    StripeError to CheckoutError        src/checkout.crn:22:31
    ?         in Handle                           src/main.crn:9:18
  ```

  (Proposed output.)
- **Cost:** small on top of what is planned.
- **Phase:** 5. It needs a decision record of its own, since it has none.
- **The line.** *Your model writes*: an agent reads where the error began in place of guessing. That is the roadmap's own reason, made true for errors from outside.

### 5. Navigation crumbs from typed routes, in the framework after v0.1

- **The idea.** TanStack's typed `staticData`, and Phoenix's checked paths [read].
- **The weakness elsewhere.** Every failure listed in meaning 1:
  - untyped data in a crumb;
  - inherited duplicates;
  - lost parent parameters;
  - crumbs that vanish silently;
  - segments used as labels;
  - i18n keys checked only at run time.
- **In Cairn** (the framework, decision 0044; the browser in Phase 10). A place is a record, and its parent is built from its own fields, so a crumb can't lose a parameter. The trail is a pure function, the same in the browser and on the server. This checks, runs and passes its test today:

  ```cairn
  interface Place {
      string Crumb();
      Place? Up();
  }

  record Billing() : Place {
      public string Crumb() => "Billing";
      public Place? Up() => None;
  }

  record Invoice(int Number) : Place {
      public string Crumb() => $"Invoice {Number}";
      public Place? Up() {
          let up: Place = Billing();
          return Some(up);
      }
  }

  record InvoiceLine(int Number, int Line) : Place {
      public string Crumb() => $"Line {Line}";
      public Place? Up() {
          let up: Place = Invoice(Number);   // the parent's parameters are its arguments
          return Some(up);
      }
  }

  List<string> Trail(Place place) {
      var crumbs = [place.Crumb()];
      var at = place.Up();
      while (at is Some(p)) {
          crumbs.InsertAt(0, p.Crumb());
          at = p.Up();
      }
      return crumbs;
  }
  ```

  - **The framework derives everything else from it:**
    - the page title;
    - `<nav aria-label="Breadcrumb"><ol>` with `aria-current="page"`;
    - `BreadcrumbList` JSON-LD, through a typed builder that escapes `<`, since `Std.Dom` has no HTML string sink (decision 0068);
    - a crumb that needs loaded data takes it as a typed field;
    - i18n label keys checked in every locale when compiling.
  - **`cairn check --emit routes`** would print the site's tree for an agent, as `--emit interface` prints a module's.
- **Now:** nothing but one line in decision 0044's Open list, so that `Http.Serve`'s plain handlers keep room for it. Avoid the name `Page`.
- **Cost:** medium, inside the framework.
- **Risks.**
  - Little value before the framework and Phase 10.
  - Google shows crumbs on desktop only since 2025 [search].
- **The line.** Weak. A small help to "your model writes": where a page sits is a type, not a guess.

### Summary

| # | Proposal | Phase | Cost | Confidence |
|---|---|---|---|---|
| 1 | A per-request ring of crumbs kept by the host (every `Log` call, written or not, and every capability call; names and numbers only), carried by the `FATAL` record, a 5xx, a failed test, an agent's failure | M7 (logs), M6 or M7 (`Http`), 5 (`Db`, `Kv`, grants), 6 (`Llm`, tools) | Small | High |
| 2 | `agent.Steps`: a typed, content-free trail of an agent's model calls, tool calls and approvals, in records, `cairn mcp` and `Manager` | 6 (numbering in 5's trace format) | Small | Medium-high |
| 3 | `[trace] keep = "failed"`: a failed request's trace kept, sealed, and replayable | 5 | Medium | Medium |
| 4 | Error return traces start at the failing call and note `From` and `MapErr` | 5 | Small | Medium |
| 5 | Navigation crumbs from typed places in the framework, with ARIA, JSON-LD and `--emit routes` | After v0.1 (framework), 10 | Medium | Low-medium for the value; high that it waits |

## Already covered

- **Logs:** structured records, levels and sampling, request ids and trace context, one `FATAL` record for a panic, the canonical line, `--emit logs`, logs in `cairn mcp` (decision 0073). Proposal 1 builds on these and re-proposes none of them.
- **Spans for every capability call:** decision 0045, item 7. Proposal 2 names steps as they name spans.
- **Record and replay:** decision 0016. **Durable runs:** decision 0045, item 1, which already keep a trace at each call for `[Durable]` functions.
- **A crumb for the model itself:** a cleared tool result leaves one line saying which call it was and that a tool that writes already ran (decision 0054).
- **Manager tickets that keep the run's recording** (Phase 7). Proposal 2 gives a ticket the steps when nothing was recorded.
- **Editor breadcrumbs:** nested document symbols in `cairn lsp`. **Following an agent's own failed edits:** `stuck` in `cairn mcp` (decision 0038).

## Not worth adopting

- **A breadcrumb API for programs** (`Breadcrumbs.Add`). `Log.Debug` already is the manual crumb, and it costs nothing when off. Two ways to say one thing is one too many.
- **`beforeBreadcrumb` or `onBreadcrumb` hooks written in Cairn.** That is code run on telemetry, which decision 0073 refused for log formatters. Crumbs hold no values, so there is nothing to scrub.
- **Values, URL paths, query strings, prompt or tool text in crumbs**, even as an option. Raise the level, or keep the trace (proposal 3).
- **Patching `fetch` or `console`, or capturing clicks by element text, in the loader.** Cairn's bindings already see every call. Clicks wait for Phase 10, and then only with names the program gives, never text from the page (Datadog's lesson [read]).
- **A ring shared across requests**, like .NET's global buffer. One user's crumbs would appear in another's crash.
- **An always-on full recording.** Decision 0016 makes recording opt-in.
- **anyhow-style `.Context("...")` strings on `Result`.** They are untyped and duplicate log templates. `MapErr` and proposal 4 cover the same need with types.
- **Crumbs as OpenTelemetry span events.** The API is being deprecated [read].
- **Navigation crumbs in the standard library, or before the framework.** There is no router or UI to derive them from (decision 0044).
- **Crumbs built from URL segments** (the Next.js and Nuxt default). Segments aren't labels, and Google recommends the user's path over the URL [read].

## Claims tested

All with `target/debug/cairn` (0.0.0). Files are in the scratchpad's `research-k` folder; nothing in the repository was changed.

| File | Command | What happened |
|---|---|---|
| (repository) | `grep -rni "breadcrumb\|crumb"` over `spec`, `docs`, `crates`, `site/index.html` | No matches |
| `crash.crn` | `cairn check`, `cairn run` | Checks. When run, the `INFO` record went to stderr as JSON, then the panic as three lines of text, exit 101. The `DEBUG` record just before it was never written, and no id joins the record and the panic. |
| `with.crn` | `cairn check` | `Log.With` is C0203, "it has `Debug`, `Info`, `Warn` and `Error`" (milestone 7) |
| `steps.crn`, `steps2.crn` | `cairn check`, `cairn run` | The `Step` and `Outcome` enums check. A `Warn` record with `{count}` and `error:` ran. A `List<Step>` hole was written as structured objects with `kind` per case. |
| `agentsteps.crn`, `agentsteps2.crn` | `cairn check`; `cairn run --grant Llm` | `agent.Steps` passes check, and so does `agent.NoSuchMember`: `Agent`'s members aren't typed yet. `run` says C0301 for `Agent` and `agent.Run`. An agent writing against `Std.Ai` today gets no error for an invented member. |
| `trail.crn` | `cairn check`, `run`, `test` | `Some(Home())` returned as a `Place?` checks, but the build says C0301, "no phase of the roadmap has taken this on yet", three times. A framework of this shape would hit it. |
| `place.crn` | `cairn check`, `run`, `test` | With `let up: Place = ...; return Some(up);` it builds, prints `Home > Billing > Invoice 42 > Line 3`, and its test passes. One chained run of the three commands was killed (exit 137); it did not happen again in four runs. |
| `colorcolor.crn` | `cairn check --format json` | Unrelated to breadcrumbs. `record Line(Product Product, int Qty)`, a field named after its type as C# code often has it, hides the `Product` constructor inside `Line`'s methods: C0207, "`Product` is `Product`, which can't be called", with no fix. Models trained on C# will write this. |
| `codegen/logs.rs`, `loader.mjs` | read | `log_on` is called for every `Log` call before any value is worked out, so a crumb for a disabled level costs one ring write. A panic is still printed as text by `run()`, and no `FATAL` record exists yet. |
