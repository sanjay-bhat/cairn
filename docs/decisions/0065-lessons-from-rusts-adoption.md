# 0065: Lessons from Rust's adoption

- Status: accepted (v0)
- Date: 2026-12-07

## Context

The maintainer pointed to a video, Fireship's "The Code Report" of 7 December 2026, "PHP's biggest defender just rebuilt his life's work in Rust...". It was read from YouTube's automatic transcript, so names may be misheard, and none of its numbers have been checked against their sources. What it says, in short:

- Taylor Otwell rebuilt Laravel in Rust in two months with coding agents, as a new framework that compiles to one binary. The compiler is pitched as the strictest reviewer there is: a column compared with the wrong type fails the build, a form that doesn't declare who may submit it doesn't compile, and SQL written like an interpolated string becomes bound parameters at compile time.
- Seven setups served the same small API. At its peak Rust handled 1,774 requests a second to PHP's 97, and Go about ten times PHP's. At a normal 50 requests a second the median was 62 ms against 78 ms. PHP used 52% more CPU. A cold Rust build took about three minutes, PHP's 27 seconds.
- The argument for Rust now: few new projects will choose PHP "because humans aren't the ones writing code anymore". When agents write the code, Rust's difficulty stops mattering and its speed is what is left.
- Against it: the TypeScript compiler was ported to Go because Go looked like the code it came from; Prisma moved its query engine from Rust to TypeScript because passing data across the boundary cost more than Rust saved; and of the 81 curl vulnerabilities confirmed this year, curl's maintainer found 14 that Rust might have prevented.

The third point is the strongest argument against Cairn: if agents write the code, why not Rust? The maintainer asked for every lesson in it that Cairn can use, and chose all five below.

## Decision

1. **Cairn proves its line against Rust, by measurement.** The model benchmark (decision 0033) gains Rust beside Cairn: the same tasks, with hidden tests in Rust, and the same models writing both. It reports, for each language, how often an answer is right the first time, how often it is right in the end, how many tries and how many tokens it takes. Built before Phase 5's AI preview release, where Cairn's case is first made to people outside the project, and run again with each new round of harder tasks. A result in which models write Rust as reliably as Cairn is published as it is, and is reason to revisit what Cairn offers.
2. **The server benchmark reports what this one did** (decision 0064). Beside the slowest 1% of requests and peak memory, which carry the bar: peak requests a second, the median at a normal load, CPU used, the size of what is deployed and the time of a cold build. Only the two numbers decision 0064 names are held to a bar; the rest are published.
3. **What crosses a boundary is measured before it is relied on.** Milestone 6's `extern` checks and copies every value that crosses, and decision 0049 copies values to plain objects for TypeScript. A benchmark times both crossings (a call with nothing, with a record, with a list of a thousand) beside the same work done on one side, with `extern` in milestone 6 and the TypeScript import in milestone 7, so a cost like the one that moved Prisma's engine is seen before an application meets it.
4. **The framework (decision 0044) checks who may call what.** An endpoint or a form that doesn't say who may call it doesn't compile, as a function that doesn't declare what it uses doesn't: the same idea as `uses`, for users in place of code. Designed with the framework, after v0.1; it is written down now so that the design starts from it.
5. **Cairn says what memory safety leaves.** Most vulnerabilities are not memory errors. Cairn's `uses` check and its capability-approved dependencies (decisions 0048 and 0063, and Phase 8's lockfile) are aimed at another kind: code reaching for what it was never meant to, a dependency included. The website says so in its security section, with a figure taken from its primary source and linked, within the home page's word budget (decision 0058). The curl figure above is not used until it has been read at its source.

## Why

- **The video's argument is Cairn's own premise turned around.** Decision 0032's line is "the language your model writes". If agents write Rust as well as they would write Cairn, the first half of the line is worth less. Only a measurement can say, and the model benchmark already has the harness, the tasks and the hidden tests.
- **The numbers that matter to a buyer are more than the bar.** Its own median latency showed users wouldn't notice the difference at a normal load; CPU and build time did differ. Cairn's build is a likely advantage over Rust's, and is published only if it is measured.
- **The boundary is where a faster language lost.** Cairn's design copies and checks values at both of its boundaries, for safety. That is a cost chosen on purpose, and it should be known.
- **"Who may submit this" is `uses` for people.** Cairn already makes code declare what it reaches; a framework that makes an endpoint declare who reaches it is the same promise, and an agent that forgets it gets a compile error with a fix rather than a hole.
- **A security claim needs a source.** A number from a video's transcript is not one.

## Consequences

- `bench/models/` gains Rust: a solution and hidden tests in Rust for each task, and the harness compiles and runs them. Its page on the site shows the two languages side by side.
- Milestone 6 gains the crossing benchmark beside `extern`, and the server benchmark's report grows (decision 0064); milestone 7 times the TypeScript boundary.
- Decision 0044's framework starts its design from point 4.
- The site's security copy is rewritten once its figure is sourced (`docs/site-redesign.md`).

## Open

- How the Rust side of the model benchmark is primed: Cairn's tasks come with a primer because models haven't seen Cairn; Rust needs none, and whether Cairn's primer makes the comparison unfair is settled when it is built.
- Whether to add Go beside Rust, since the video's numbers put it between PHP and Rust and the TypeScript compiler chose it.
