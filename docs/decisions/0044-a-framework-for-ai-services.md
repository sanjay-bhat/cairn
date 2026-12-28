# 0044: An official framework for AI services, in its own repository, once packages exist

- Status: accepted (v0); its name is Dolmen ([0076](0076-names-from-stone.md)), and it is Phase 9 ([0130](0130-phase-9-is-dolmen.md))
- Date: 2026-12-05

## Context

C# has ASP.NET on .NET and Ruby has Rails. The maintainer asked whether Cairn should have a framework of its own, and if so in a new public repository.

What a framework gives a language is conventions: where a route goes, where a test goes, what a command generates. Rails now argues openly that its conventions are a map for coding agents, so that the code they write lands where an experienced Rails programmer would put it. Practitioners say the same, and add that agents still drift toward old versions and need the conventions written down for them. No controlled benchmark of this was found; it is the framework's own case, made by its advocates.

Two languages closest to Cairn show how a framework arrives:

- **Gleam's** server framework, Wisp, was started by the language's creator and extracted from real applications. It is a package of its own, beside Lustre for the browser.
- **MoonBit's** front-end framework, Rabbita, lives in a community organisation and was proven by building the language's own package site and website with it.

Cairn's own plan points the same way. Decision 0041 sets the v0.1 standard library by an application built in Cairn, and decision 0033 makes a Stripe client the first real library after Phase 4. Packages, which a framework in its own repository needs, arrive in Phase 8. HTTP servers, `async` and the hosts are Phase 4's second half; the AI library is Phase 6; evals and replay are Phase 7.

## Options

### Whether there is an official framework

**A. Yes, in its own repository, once packages exist.** Decided now, so that the standard library leaves room for it; built after Phase 8, extracted from the first real application.

**B. Yes, starting now in this repository**, as a folder moved out once packages exist. It would be written against a language that is still changing (no `async`, no permissions, no AI library yet), and the language's repository would grow.

**C. No official framework**, as Go has none: the standard library has HTTP, databases and the AI pieces, and frameworks are others'. Agents would have no conventions to rely on, which is the main argument for having one.

### What it is for

**A. AI services and agents.** Conventions for routes, tools, agents, evals and migrations; a tool served over both HTTP and MCP; permissions for each route. Cairn's own purpose, and a place no framework leads yet.

**B. General web applications, as Rails**: routes, views, models, jobs, mail. A well-trodden shape with strong competition; AI as an add-on.

**C. Server and browser together**, as Lustre or Rabbita. It waits for Phase 10's UI signals, so it is the latest to arrive.

## Decision

**An official framework for AI services and agents (A), in its own public repository, begun once Phase 8's packages exist (A).**

### What it does

- **Conventions an agent can rely on**: one place each for routes, tools, agents, evals and background work. Under decision 0039 a folder is a namespace, so the conventions are folders, and the scaffolding writes them into the project's `AGENTS.md`, where an agent reads them. (Migrations already have their place, `db/`, from the language: decision 0043.)
- **A tool is served twice**: a `[Tool]` function is an HTTP endpoint and an MCP tool, from one declaration, with its schema from its types (chapter 5).
- **Permissions per route, to read**: what a route may touch is what its function declares in `uses`, checked by the compiler, so a route's reach is in its signature and in the interface the compiler prints (decision 0040). The host's grant is still for the whole program (chapter 3): a service gets what its routes need together. A grant for each route would need grants for each export, which nothing plans yet (see Open).
- **Evals and recorded runs by convention**: an eval beside the agent it measures, and a recorded run as a test, without setting either up.
- **Scaffolding**: a command makes a new service with all of the above, an `AGENTS.md` that states the conventions, and one passing test.
- **Deployment to the hosts Cairn runs on**: Node and edge workers first.

### Where the line is

- **The language's repository keeps the standard library**: HTTP requests and responses and a binding to serve them, `Db` (decision 0043), models, tools and agents (Phase 6), evals and recordings (Phase 7).
- **The framework holds conventions**: routing, what runs around a request, scaffolding, deployment adapters.
- **The rule for what goes where**: if two frameworks would each need it, it belongs in the standard library. So the standard library's handlers are plain functions with no hidden global state, which any framework can route to.

### When, and how

- **After Phase 8 (v0.1)**, when packages exist and the language's surface has settled.
- **Extracted from the first real application built in Cairn**, as Wisp was: the application is written on the standard library first, and the framework is what that application turns out to repeat. A framework designed before any application uses it guesses at what applications need.
- **In a new public repository**, under the same licence as the language (MIT or Apache-2.0), created when the work begins and with the maintainer's agreement. Its name is chosen then.
- **Before then, nothing is built.** The standard library is designed with the framework in mind, and the roadmap shows where it comes.

## Why

- **Conventions are what agents need most and get least from a language alone.** A framework makes "where does this go" a fact instead of a guess, which is the line's first half (decision 0032).
- **AI services are Cairn's purpose**, and a framework that serves tools over HTTP and MCP from one declaration, with permissions checked per route, is something only a language with `uses` and typed tools can offer.
- **Extracting it from a real application** is how both nearby languages got theirs, and it keeps the framework honest: each convention is one an application needed.
- **Its own repository** lets it be released and versioned apart from the compiler, and keeps the language's repository about the language.
- **Waiting for packages** avoids two moves (into this repository, then out) and avoids an API written against parts of the language that don't exist yet.

## Consequences

- Nothing is built now, and the roadmap gains the framework after v0.1.
- **The language owes it an HTTP server binding, which no phase has yet.** Phase 4's bindings are `fetch`, the DOM and canvas. Phase 4's second round of design, on hosts, has to place serving HTTP (Phase 6's `cairn serve --mcp` needs the same thing), and the roadmap now says so.
- The standard library's designs (HTTP in Phase 4's second round, decision 0043's `Db`, the AI library in Phase 6) are reviewed against one more question: can a framework route to this without a global?
- Until the framework exists, examples and the first applications show services written on the standard library alone. That is the material the framework is extracted from.
- A new public repository will be created later, with the maintainer's agreement; nothing is published by this record.

## Open

- The framework's name.
- Grants for each route or export, so that a read-only route could run under a read-only grant inside one service.
- How a package's own migrations join a project's (decision 0043 leaves it open too).
- Whether `cairn new` takes a template from a package, so the framework's scaffolding is the language's command, or the framework brings its own.
- Which deployment targets come first beyond Node and edge workers.
- Whether background work (queues, scheduled jobs) is the standard library's or the framework's.
