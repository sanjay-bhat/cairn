# 0026: The playground: the compiler in the visitor's browser, with no server

- Status: accepted (v0)
- Date: 2026-12-01

## Context

The roadmap promises a playground: a page where anyone can try Cairn with nothing installed. Phase 3 milestone 3 builds it. The compiler is a Rust library with no dependencies beyond the two that write and validate WebAssembly, so it can itself be compiled to WebAssembly. The questions are where programs are compiled and run, how the compiler is packaged for the browser, and what stops a program that never finishes.

## Options

| Option | Why not |
|---|---|
| **Compile and run in the browser, in a worker** | Chosen |
| A server that compiles and runs what visitors send | Costs money and needs sandboxing, rate limits and upkeep; and a visitor's code leaves their computer. Cairn's output is WebAssembly, which the browser already runs safely |
| Compile in the browser on the page's own thread | A slow check freezes typing, and a program that loops forever freezes the tab with no way to stop it |

For packaging:

| Option | Why not |
|---|---|
| **A plain module with a few exported functions, and hand-written JavaScript beside it** | Chosen |
| `wasm-bindgen` and `wasm-pack` (what Gleam's playground uses) | Two more tools in every build and in CI, and generated JavaScript to keep in step, for an interface of four functions that pass text |

## Decision

**The compiler is built for the browser** as `compiler.wasm` (`crates/cairn-wasm`, target `wasm32-unknown-unknown`). It is the same library the `cairn` command uses, so the playground reports what `cairn check` reports (but for the nesting limits below). It exports functions to check, build and format a program; text crosses as UTF-8 written into the module's memory, and the reply is a JSON report plus, after a build, the program's WebAssembly.

**Everything happens in the visitor's browser.** No program is sent anywhere; the site stays a folder of static files.

**The compiler and the programs it builds run in a worker**, not on the page:

- Typing is checked as it happens, without holding up the page.
- A program that runs for more than five seconds is stopped by ending the worker, and a new one is started. The visitor can stop it sooner.
- A program that prints more than the page can show (200,000 characters, whether in many lines or one) is stopped.
- If the compiler itself stops (a bug), the page says so, shows nothing stale about the text, and the compiler is started again. One that doesn't answer in 25 seconds is restarted too.

**The page** (`/play/`) has an editor, Run, Format, examples, and a link that holds the whole program after the `#` (the part of an address browsers don't send to a server). It shows output, problems as text with a button for each fix the compiler offers, and the same report as JSON. The home page's errors section uses the same compiler for mistakes the visitor types.

**The size budgets of decision 0007 are now checked** whenever the site is built, which CI does on every push: `compiler.wasm` (3 MB compressed, 10 MB not) and hello world with its loader (20 KB, 50 KB). Brotli is used where the tool is installed and gzip otherwise; gzip compresses less, so passing with it is passing.

## Why

- **No server** is the cheapest thing to run and the easiest to trust, and it's only possible because the compiler is small: about 360 KB compressed against a budget of 3 MB.
- **A worker** is the only way a web page can stop code that doesn't stop itself.
- **One compiler everywhere** (decision 0002's query database) means the playground can't drift from the command-line tool: there is no second implementation to keep in step.
- **Hand-written glue** keeps the build to `cargo build` and the site script. If the interface grows past passing text, `wasm-bindgen` is still there.

## Consequences

- Building the site needs Rust's `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`).
- In the browser the compiler has no threads, so it can't give itself the large stack it uses natively: it runs on the engine's own, which is much smaller and can't be asked for. The parser's limits are therefore lower there: about 90 brackets inside each other and 500 operations in one chain, against about 500 and 10,000 for `cairn`. Past them a program gets the same "nested too deeply" error (C0116). This is the one place the playground and `cairn check` can disagree.
- Running a compiled program needs a browser with WebAssembly GC (Chrome 119, Firefox 120, Safari 18.2). The compiler itself needs only workers that load modules (Firefox 114, Safari 15), so in between, checking and formatting work and the page says why Run doesn't.
- A fix is offsets into the text that was checked. The pages apply one only to exactly that text: once the visitor types, the buttons go until the next check.
- The loader (`.mjs`) accepts a module the caller already holds (`instantiate({ bytes })`), which is how the playground runs what it just compiled.

## Open

- **The third budget** in decision 0007, a typical AI example at 60 KB, can't be checked until Phase 6 compiles one.
- **Permissions in the playground**: a program that `uses Net` or `Fs` (Phase 5) will need the page to decide what it may reach.
- **`wasm-opt`** isn't run on `compiler.wasm`; it would make it smaller, and the budget has room.
