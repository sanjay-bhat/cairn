<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/cairn-lockup-dark.svg">
    <img src="brand/cairn-lockup.svg" alt="Cairn" width="420">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/sanjay-bhat/cairn/releases"><img alt="latest release" src="https://img.shields.io/github/v/release/sanjay-bhat/cairn?include_prereleases&style=for-the-badge&label=release&color=465263"></a>
  <img alt="status: Phase 3, tooling" src="https://img.shields.io/badge/status-Phase%203%20%C2%B7%20tooling-d8b46a?style=for-the-badge">
  <img alt="licence: MIT or Apache 2.0" src="https://img.shields.io/badge/licence-MIT%20%7C%20Apache--2.0-2f3946?style=for-the-badge">
  <img alt="built with Claude" src="https://img.shields.io/badge/built%20with-Claude-d97757?style=for-the-badge">
</p>

# Cairn

**The language your model writes and your product can safely run.** Cairn is a language for building AI software: C#-style syntax, Rust-style types, permissions declared on every function, and it compiles to WebAssembly so the same code runs in the browser, on servers and at the edge.

That line is where Cairn is going, and half of it is true today ([decision 0032](docs/decisions/0032-positioning.md)). Coding agents have what they need to write it: one style, errors that carry their own fix, typed holes, and a server that answers their questions. Permissions are written and read today, and nothing more: the compiler doesn't yet check that a function calls only what its `uses` covers, and nothing enforces them when a program runs. Both arrive in Phase 5. Until then a program is contained by what its loader offers, which is printing and nothing else.

> **Status: Phase 3, tooling.** Phase 2 (heap data on Wasm GC) is done. The compiler checks the whole language and runs programs with numbers, strings, functions, control flow, records, classes, enums, tuples, generics, interfaces, `Option`, `Result`, lists, lambdas, maps, sets, and bytes shared with JavaScript without a copy; `async`, permissions and the AI features come in later phases. This repository holds the compiler, the [language specification](spec/README.md), the [design decisions](docs/decisions/README.md) and eleven [sample programs](examples/). [docs/phase-3.md](docs/phase-3.md) has the current milestones, and the [roadmap](https://cairnlang.ing/roadmap/) shows what comes next. The [website](https://cairnlang.ing/) runs real Cairn programs in your browser.

## A taste

```cairn
uses Llm;

/// How the customer feels about the product.
enum Sentiment { Positive, Negative, Mixed(string Reason) }

record Review([Range(1, 5)] int Stars, Sentiment Sentiment, string Summary);

// The JSON schema sent to the model comes from `Review`, doc comments included.
// The reply is parsed into a Review, or the call returns a typed ModelError.
async Result<Review, ModelError> Triage(string text) uses Llm =>
    await Llm.Ask<Review>($"Classify this product review.\n\n{text}");

[Replay("cassettes/broken-lid.jsonl")]   // tests answer from a recording: offline, free, exact
test "a broken lid is a problem" {
    let review = (await Triage("Looks great, but the lid broke in a week.")).Unwrap();
    Assert.True(review.Sentiment is Sentiment.Mixed(_));
}
```

## What makes it different

| | |
|---|---|
| **Typed AI building blocks** | Schemas come from your types, `[Tool]` turns a function into a tool definition, and model output is parsed into real types. The compiler checks all of it. |
| **Declared permissions** | `uses Net`, `uses Llm`, `uses Fs`. The compiler checks them, the host grants them, and the WebAssembly sandbox enforces them (Phase 5: today they are declared only). Agent-written code and dependencies can't reach what you didn't allow. |
| **Easy for AI to write** | One way to do things, a formatter with no options, compiler errors as JSON with fixes, and docs generated for LLMs. |
| **Tests and evals built in** | `test` and `eval` blocks, with record-and-replay for model calls. |
| **Runs wherever WebAssembly runs** | Browsers, Node, Deno, Bun and edge workers; phones through a web view, and natively from Phase 13. Uses the host's garbage collector, so there is no runtime to download. |

## Read more

- **[Guide for new contributors](docs/guide.md)**: what Cairn is, setting up, how we work, and every phase step by step, for someone doing this for the first time
- **[Language specification](spec/README.md)**: seven chapters, from syntax to the runtime
- **[Design decisions](docs/decisions/README.md)**: why Cairn works the way it does, one record per decision
- **[Sample programs](examples/)**: eleven complete programs, three of them AI programs
- **[Website](https://cairnlang.ing/)**: Two Sum in C#, Rust and Cairn side by side, real compiler errors and fixes, and programs that run in your browser ([source](site/index.html))
- **[Roadmap](https://cairnlang.ing/roadmap/)**: fourteen phases, with diagrams ([source](docs/roadmap.html))
- **[Brand](brand/BRAND.md)**: the logo, colours and rules

## Roadmap

| Phase | | Done when |
|---|---|---|
| 0 | Spec and decisions ✅ | Spec v0 with 10 sample programs, 3 of them AI |
| 1 | Language core, incremental compiler, `wasm-opt` ✅ | Numeric programs run; a missing `match` case gives a JSON error with a fix |
| 2 | Heap data on Wasm GC ✅ | Two-sum, BFS on a grid and a linked list run; bytes reach JS without a copy |
| **3** | **Tooling, editors, playground, benchmarks** ← now | VS Code, JetBrains, Visual Studio, Neovim, Vim, Emacs, Helix, Zed and Sublime Text show errors and types; the playground is live; benchmarks run in CI |
| 4 | Runs everywhere | The same program runs in a browser, Node and an edge worker |
| 5 | Permissions | Code without `uses Net` can't fetch |
| 6 | AI standard library | A tool-using agent with typed output in 50 lines |
| 7 | Evals and replay | CI runs evals offline from recordings |
| 8 | Packages, docs, **v0.1** | A Cairn library installs from npm into a TypeScript project |
| 9–13 | After v0.1 | Notebook, UI with signals, WebGPU and Rust interop, typed data tables, native iOS and Android apps |

## The command-line tool

Each release attaches `cairn` for macOS, Linux and Windows. `cairn check` reports syntax and type errors as text, or as JSON with machine-applicable fixes for tools and coding agents. `cairn test` runs `test` blocks and the code examples in doc comments, each on a fresh copy of the program, and reports as text or JSON. A panic names the file, line and column of every frame on its stack. `cairn fmt` formats files in the one style (`--check` for CI). `cairn lsp` is the language server for editors: errors with quick fixes, hover, go to definition, rename and completion ([editor packages](editors/README.md) for VS Code, Neovim, Emacs, Vim, Helix and more). `cairn mcp` is the same for coding agents, as a Model Context Protocol server: errors with fixes, types, definitions, references, docs, test results and what each error code means ([how to connect one](docs/agents.md)). Write `todo()` where code isn't written yet, and `cairn check` says the type it needs and what in scope has it. Other commands say which phase brings them.

How fast it runs, next to TypeScript and Rust, is measured on every build: see the [benchmarks](https://cairnlang.ing/bench/).

To try Cairn with nothing installed, the [playground](https://cairnlang.ing/play/) runs the same compiler in your browser: it checks as you type, applies the fixes it offers, and runs the program.

```bash
cairn check examples/08-ai-triage.crn
```

```bash
cairn check --format json examples/*.crn
```

`cairn check --watch` keeps checking: it reports again whenever a file changes, re-checking only what changed.

`cairn build` compiles a program to WebAssembly plus a small JavaScript loader, and `cairn run` builds and runs it with Node.js 22 or later. That covers numbers, strings, functions and control flow (Phase 1, as in [examples/11-numbers.crn](examples/11-numbers.crn)) and records, classes, enums with data, tuples, generics, interfaces, `Option` and `Result` with `?`, `??` and `?.`, lists, string methods and number formats, lambdas with shared captures, `Map`, `Set` and `Deque`, and `Bytes` and `Buffer<T>` in linear memory (all of Phase 2; every example that doesn't need `async` or the AI library runs, such as [examples/02-two-sum.crn](examples/02-two-sum.crn)); code that needs a later milestone or phase gets an error that names it. [docs/phase-2.md](docs/phase-2.md) says what's next. If Binaryen's `wasm-opt` is installed, builds are optimised with it.

```bash
cairn run examples/11-numbers.crn
```

```bash
cairn build --release examples/11-numbers.crn
```

To build it from source:

```bash
cargo build --release
```

## Editors

Cairn has one language server (`cairn lsp`) and two highlighting grammars, with a package for each editor in [`editors/`](editors/README.md). VS Code (and Cursor), Neovim, Emacs, Vim and Helix are tested by running them; Zed and Sublime Text have untested drafts; JetBrains IDEs and Visual Studio have instructions ([decision 0029](docs/decisions/0029-editor-packages.md)). Each release attaches the VS Code extension. On GitHub itself, `.crn` files are highlighted as C#, the closest match, until GitHub knows the language.

## Working on Cairn with Claude Code

This repository ships two [Claude Code](https://claude.com/claude-code) skills in `.claude/skills/`:

- **cairn-code** writes and reviews Cairn programs that follow the spec.
- **cairn-spec** changes the spec the right way: a decision record, matching examples and an updated roadmap.

Open the repository in Claude Code and ask, for example, "write a Cairn program that summarises a web page" or "spec out scoped capabilities".

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Commit messages decide the release version.

## Licence

Cairn is dual-licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option.
