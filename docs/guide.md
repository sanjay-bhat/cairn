# Building Cairn: a guide for your first time

This guide is for someone joining the Cairn project with little or no experience of building a programming language, or of working on a shared code base. It explains what we're building, the words you'll meet, how to set up your computer, how we work together, and then every phase of the plan, step by step.

You don't need to read it all at once. Read sections 1 to 5 before you start; come back to section 6 for the phase you're working on.

**Contents**

1. [What Cairn is](#1-what-cairn-is)
2. [Words you'll meet](#2-words-youll-meet)
3. [Setting up your computer](#3-setting-up-your-computer)
4. [A tour of the repository](#4-a-tour-of-the-repository)
5. [How we work together](#5-how-we-work-together)
6. [The phases, one by one](#6-the-phases-one-by-one)
7. [Your first contribution](#7-your-first-contribution)
8. [When you're stuck](#8-when-youre-stuck)

---

## 1. What Cairn is

Cairn is a new programming language. It's meant for people building software that uses AI models: chat assistants, agents that call tools, programs that check the quality of a model's answers.

It borrows from three languages people already know:

- **C#** for how code looks: `int Add(int a, int b) => a + b;`
- **Rust** for how types work: no `null` (a missing value is an `Option`), no exceptions (a failure is a `Result`), and `match` that must handle every case.
- **JavaScript** for where it runs: anywhere a web browser or Node.js runs.

Here's a small Cairn program:

```cairn
foreach (i in 1..=15) {
    let s = match ((i % 3, i % 5)) {
        (0, 0) => "FizzBuzz",
        (0, _) => "Fizz",
        (_, 0) => "Buzz",
        _ => $"{i}",
    };
    Console.Print(s);
}
```

A language is two things:

1. **A specification** (the "spec"): a written description of what programs mean. Ours is in [`spec/`](../spec/README.md).
2. **A compiler**: a program that reads code written in the language and turns it into something a computer can run. Ours is written in Rust, in [`crates/`](../crates/), and turns Cairn into **WebAssembly**.

Most of the work is building the compiler and the tools around it, one phase at a time.

---

## 2. Words you'll meet

You'll see these words everywhere. You don't need to understand them deeply yet; come back here when one is confusing.

**About languages and compilers**

| Word | What it means |
|---|---|
| **Source code** | The text a programmer writes, in `.crn` files for Cairn. |
| **Compiler** | A program that reads source code and produces a program a computer can run. It also finds mistakes before the program runs. |
| **Lexer** | The first step of the compiler. It cuts the text into **tokens**, the "words" of the language: `let`, `x`, `=`, `5`, `;`. |
| **Parser** | The second step. It arranges tokens into a tree that shows the program's structure (which `if` an `else` belongs to, what's inside a function). |
| **Syntax tree** (or **AST**) | That tree. Each node is a piece of the program: a function, a loop, an addition. |
| **Syntax error** | A mistake in how code is written, like a missing `;`. The parser finds these. |
| **Type** | What kind of value something is: `int` (a whole number), `string` (text), `bool` (true or false). |
| **Type checker** | The step that makes sure values are used correctly: you can't add a number to `true`, or call a function with the wrong number of arguments. |
| **Type error** | A mistake the type checker finds. |
| **Diagnostic** | A message from the compiler about a problem, with a code like `C0204`, a location, and sometimes a suggested **fix**. Every code is listed in [`docs/errors.md`](errors.md). |
| **Code generation** (or **codegen**) | The step that turns the checked program into WebAssembly. |
| **Exhaustive `match`** | A `match` that handles every possible value. Cairn refuses a `match` that forgets a case and tells you which case is missing. |
| **Standard library** | The functions and types that come with the language, like `Console.Print` or `List`. |
| **Runtime** | Whatever has to be present while a program runs. Cairn uses the browser's or Node's own machinery, so there's very little of its own. |

**About WebAssembly**

| Word | What it means |
|---|---|
| **WebAssembly** (or **Wasm**) | A compact, fast format for programs that every modern browser and Node.js can run safely. Our compiler outputs `.wasm` files. |
| **Wasm GC** | A newer part of WebAssembly where the browser manages memory for you (GC means "garbage collection": cleaning up values nobody uses any more). Cairn relies on it. |
| **Host** | The program that runs a Wasm module: a browser, Node.js, Deno, Bun, or an app. |
| **Loader** | A small JavaScript file that starts a Wasm module and connects it to the host. `cairn build` writes one next to each `.wasm` file. |
| **Import / export** | What a Wasm module needs from its host (imports, like "print this text") and what it offers back (exports, like a function JavaScript can call). |
| **Trap** (or **panic**) | When a program hits a bug it can't continue past, like dividing by zero, it stops with a message. Cairn calls that a panic. |
| **`wasm-opt`** | A tool from the Binaryen project that makes Wasm files smaller and faster. |

**About working together**

| Word | What it means |
|---|---|
| **Git** | The tool that records every change to the code, so we can see history and undo mistakes. |
| **Repository** (or **repo**) | The project's folder, with its whole history. Ours is on GitHub: [sanjay-bhat/cairn](https://github.com/sanjay-bhat/cairn). |
| **Commit** | One saved change, with a message saying what changed and why. |
| **Branch** | A separate line of work. You change code on a branch so `main` stays working. |
| **`main`** | The main branch. Everything on it is released and deployed. |
| **Pull request** (or **PR**) | A request to merge one branch into another. Others review it there before it's accepted. |
| **Review** / **approval** | Someone reads your PR, comments, and approves it when it's ready. |
| **CI** (continuous integration) | Automatic checks that run on every push and PR: formatting, lints, tests. Ours are in [`.github/workflows/`](../.github/workflows/). |
| **Release** | A published version of the `cairn` tool that people can download. |

**About our plan**

| Word | What it means |
|---|---|
| **Phase** | One big stage of the plan, numbered 0 to 13. Each has a goal and a "done when" test. |
| **Milestone** (or **sub-task**) | One piece of a phase, like "M3. Code generation" in Phase 1. |
| **Decision record** | A short document explaining one design choice and why we made it. They're in [`docs/decisions/`](decisions/README.md). |
| **Independent review** | Before a milestone is merged, a reviewer who didn't write the code reads it and tries to break it. |

---

## 3. Setting up your computer

You need four tools. Install them in this order.

**1. Git**, to download the code and record changes.

- macOS: run `xcode-select --install` in Terminal.
- Windows: install [Git for Windows](https://git-scm.com/download/win).
- Linux: use your package manager, for example `sudo apt install git`.

Check it worked:

```bash
git --version
```

**2. Rust**, the language the compiler is written in. Rust also needs a C linker, which some machines lack:

- macOS: the `xcode-select --install` step above already installed it.
- Linux: install your distribution's build tools, for example `sudo apt install build-essential`.
- Windows: rustup offers to install the Visual Studio C++ Build Tools; say yes.

Install Rust with [rustup](https://rustup.rs), then add the formatter and linter:

```bash
rustup component add rustfmt clippy
```

```bash
cargo --version
```

`cargo` is Rust's build tool. You'll use it for almost everything. If your terminal says `command not found: cargo`, open a new terminal window, or run `source ~/.cargo/env`: the installer tells new terminals where Rust is, but not the one already open.

**3. Node.js**, version 22 or later, to run compiled Cairn programs. Install the "LTS" version from [nodejs.org](https://nodejs.org).

```bash
node --version
```

**4. The GitHub CLI** (`gh`), optional but handy for pull requests. Install it from [cli.github.com](https://cli.github.com), then sign in:

```bash
gh auth login
```

**On Windows**, run the commands in this guide in **Git Bash** (installed with Git for Windows), not PowerShell or Command Prompt: scripts like `scripts/check.sh` and tools like `grep` need it.

**Optional: Binaryen**, for optimised builds. On macOS, `brew install binaryen`; elsewhere, download it from [Binaryen's releases](https://github.com/WebAssembly/binaryen/releases). Without it, builds work but aren't optimised.

### Get the code and build it

```bash
git clone https://github.com/sanjay-bhat/cairn.git
```

```bash
cd cairn
```

Build the compiler. The first build downloads a few libraries and takes a minute or two:

```bash
cargo build
```

Run the same checks CI runs: formatting, lints and all the tests.

```bash
scripts/check.sh
```

If it ends with `ok`, everything works. Turn on the hook that runs these checks before every push, so you find problems before CI does:

```bash
git config core.hooksPath .githooks
```

### Try the compiler

Check a program for mistakes:

```bash
cargo run -q -- check examples/03-shapes.crn
```

(`cargo run -q --` runs our `cairn` tool; everything after `--` goes to `cairn`.)

Run a program:

```bash
cargo run -q -- run examples/11-numbers.crn
```

Now break something on purpose to see an error. Make a file `try.crn` containing:

<!-- expect: C0204 -->
```cairn
let x: int = "hello";
```

```bash
cargo run -q -- check try.crn
```

You'll see error `C0204`, pointing at `"hello"`, saying it expected an `int`. That's the type checker at work. Delete `try.crn` when you're done.

---

## 4. A tour of the repository

```text
cairn/
├── spec/                 The language specification: the source of truth
├── examples/             Sample programs; each one must match the spec
├── docs/
│   ├── decisions/        One record per design decision
│   ├── errors.md         Every error code
│   ├── phase-N.md        Each phase's plan and status (now phase-2.md)
│   ├── references.md     Other open-source languages we learn from
│   ├── roadmap.html      The roadmap page (also on GitHub Pages)
│   └── guide.md          This guide
├── crates/
│   ├── cairn/            The `cairn` command-line tool
│   └── cairn-compiler/   The compiler itself
│       ├── src/syntax/   Lexer, parser and syntax tree
│       ├── src/check/    Name resolution, type checking, exhaustiveness, field rules
│       ├── src/codegen/  WebAssembly output, Wasm GC objects, and the JavaScript loader
│       ├── src/db.rs     The query database every caller goes through
│       ├── src/diag.rs   Diagnostics: error messages, text and JSON
│       └── tests/        Tests that run the compiler on small programs
├── tests/corpus/         Programs with their expected errors and output
├── site/                 The website's home page (built by scripts/build-site.py)
├── brand/                The logo (locked; don't redesign it unless asked)
├── scripts/check.sh      Runs every check CI runs
├── .github/workflows/    CI, releases, the website, security scans
├── AGENTS.md             Rules for AI coding agents working on the repo
└── CONTRIBUTING.md       Rules for everyone
```

### How a program goes through the compiler

```mermaid
flowchart LR
    A[".crn source"] --> B["Lexer<br/>text → tokens"]
    B --> C["Parser<br/>tokens → syntax tree"]
    C --> D["Type checker<br/>is it used correctly?"]
    D --> E["Code generator<br/>tree → .wasm"]
    E --> F["wasm-opt, if installed<br/>smaller, faster"]
    F --> G[".wasm + .mjs loader"]
    G --> H["Node or a browser<br/>runs it"]
    B -. "syntax errors" .-> X["Diagnostics<br/>text or JSON"]
    C -. "syntax errors" .-> X
    D -. "type errors" .-> X
    E -. "not supported yet" .-> X
```

The checker doesn't stop at the first mistake: it reports as many errors as it can in one go, syntax and type errors together. Only the code generator needs a program with no errors. `cairn check` stops after the type checker; `cairn build` goes all the way to the `.wasm` file; `cairn run` also runs it.

---

## 5. How we work together

### Branches

Work happens on branches, and `main` only gets work that's ready, because every change to `main` is released. The maintainer and the project's AI agent push to phase branches directly. `main` is different: the only way in is a pull request that the maintainer approves, with the checks passing. If you don't have write access, you'll use a pull request from a fork (step 4 below).

| Branch | For | Example | Merges into |
|---|---|---|---|
| `phase-N` | One whole phase | `phase-1` | `main`, when the phase is done |
| `phase-N-<task>` | A milestone worth keeping apart (optional) | `phase-1-m3-codegen` | Its `phase-N` branch |
| `<topic>` | Work outside a phase | `process-ide-support` | `main` |

```mermaid
gitGraph
    commit id: "main"
    branch phase-1
    checkout phase-1
    commit id: "M1: lexer, parser"
    branch phase-1-m2-checking
    commit id: "types"
    checkout phase-1
    merge phase-1-m2-checking id: "M2 PR"
    branch phase-1-m3-codegen
    commit id: "wasm"
    checkout phase-1
    merge phase-1-m3-codegen id: "M3 PR"
    checkout main
    merge phase-1 id: "Phase 1 → release"
```

### The life of a change

1. **Start a branch** from the branch you're building on:

   ```bash
   git switch phase-1
   ```

   ```bash
   git switch -c phase-1-m4-incremental
   ```

2. **Make small commits** as you go. Each commit message starts with a type. The types group the release notes, and from v0.1 on they also decide the next version number (until then every release is `0.0.x`; [CONTRIBUTING.md](../CONTRIBUTING.md) has the full table, including `perf:` and `feat!:` for breaking changes):

   | Prefix | For |
   |---|---|
   | `feat:` | A new feature |
   | `fix:` | A bug fix |
   | `spec:` | A change to the language specification |
   | `docs:` | Documentation only |
   | `chore:` | Tooling, CI, dependencies |

   ```bash
   git commit -m "feat: cache parse results by content hash"
   ```

3. **Check before pushing**: `scripts/check.sh` (the pre-push hook does it for you).

4. **Push the branch.** Maintainers push to the phase branch directly. Everyone else opens a pull request into the phase branch: you can't push to `sanjay-bhat/cairn`, so first make your own copy with GitHub's **Fork** button and push there.

   ```bash
   git push -u origin phase-1-m4-incremental
   ```

   ```bash
   gh pr create --base phase-1
   ```

   The `--base phase-1` matters: GitHub assumes `main` unless told otherwise. On the website, pick `phase-1` in the **base** dropdown before clicking **Create pull request**.

5. **Independent review**, after each milestone. Someone who didn't write the code reviews it and tries to break it (ask for a reviewer in the PR if nobody has offered; for an AI agent's work, it's a fresh agent with none of the original context): odd inputs, edge cases, very large programs. You fix what they find. For the compiler, the reviewers so far have found real bugs every time, so this step matters.

6. **CI must pass.** The checks named `compiler` and `spec` must be green. Nothing on GitHub forces this yet, so it's on you: a red check gets fixed before anything else.

7. **Merge.** When a milestone or phase is done and reviewed, a pull request takes its branch into `main`, and the maintainer approves it. A pull request from a fork is merged by a maintainer once steps 5 and 6 are done. (GitHub doesn't let anyone approve their own pull request, which is why the AI agent opens any pull requests as a separate GitHub App, `cairn-claude-agent`.)

8. **Release.** When a phase branch merges into `main`, a release is built automatically with the `cairn` tool for macOS, Linux and Windows, and the website updates.

### Rules worth remembering

- **The spec is the source of truth.** If the compiler and the spec disagree, one of them is wrong; find out which before changing either.
- **Language changes need a decision record** and the maintainer's agreement. The steps are written down in [`.claude/skills/cairn-spec`](../.claude/skills/cairn-spec/SKILL.md) (a "skill" is a set of instructions AI agents follow; people can read it too).
- **Every error has a code** in [`docs/errors.md`](errors.md), and a code never changes meaning.
- **Every example** in `examples/` must be listed in `spec/README.md`; CI checks.
- **Cairn code** uses C# naming: `PascalCase` for types and functions, `camelCase` for variables.

---

## 6. The phases, one by one

There are fourteen phases. Phases 0 to 8 lead to the first public release, **v0.1**. Phases 9 to 13 come after it.

Some phases depend on others. An arrow points from a phase to the phases that need it: Phase 1 needs Phase 0, and so on. Phases 9 to 13 come after v0.1:

```mermaid
flowchart LR
    P0["0 Spec"] --> P1["1 Language core"]
    P1 --> P2["2 Heap data"]
    P2 --> P3["3 Tools"]
    P2 --> P4["4 Runs everywhere"]
    P4 --> P5["5 Permissions"]
    P5 --> P6["6 AI library"]
    P3 --> P7["7 Evals"]
    P6 --> P7
    P3 --> P8["8 Packages, v0.1"]
    P7 --> P8
    P3 --> P9["9 Notebook"]
    P4 --> P10["10 UI"]
    P2 --> P11["11 WebGPU, Rust"]
    P4 --> P11
    P6 --> P12["12 Data tables"]
    P4 --> P13["13 iOS, Android"]
```

The **critical path**, the chain that decides how soon v0.1 can ship, is 0 → 1 → 2 → 4 → 5 → 6 → 7 → 8. Phase 3 can happen alongside 4 to 6.

Each phase below has:

- **Goal**: what it achieves, in plain words.
- **Why it matters**: what would go wrong without it.
- **Steps**: the sub-phases. For Phases 1 and 2 these are the actual milestones; for later phases they're the planned pieces, which become milestones when the phase starts.
- **Done when**: the test that says the phase is finished.
- **You'll learn**: the ideas you'll pick up working on it.

Status as of 1 December 2026: Phases 0 and 1 are done (Phase 1 released as v0.0.7); Phase 2 is done (released as v0.0.21); Phase 3 has started.

---

### Phase 0: Spec and decisions ✅

**Goal:** decide what the language is, on paper, before writing any compiler.

**Why it matters:** changing a language after people use it is painful. It's much cheaper to argue on paper. Some decisions (like how generic code works across files) shape the whole compiler, so they have to come first.

**Steps**

| # | Step | What it produced |
|---|---|---|
| 0.1 | Write the spec chapters | [`spec/`](../spec/README.md): syntax, types, permissions, async, AI, modules, runtime |
| 0.2 | Decide how generic code works across separately compiled files | [Decision 0004](decisions/0004-generics-across-modules.md) |
| 0.3 | Decide the permission model: which capabilities exist and how a host grants them | [Decision 0005](decisions/0005-permissions.md) |
| 0.4 | Decide how strings are stored | [Decision 0006](decisions/0006-strings.md) |
| 0.5 | Set a size budget: 20 KB for hello world, 3 MB for the compiler (both compressed) | [Decision 0007](decisions/0007-size-budget.md) |
| 0.6 | Write ten sample programs, three of them AI programs | [`examples/`](../examples/) |
| 0.7 | Set up the repository: licence, CI, releases, website, skills for AI agents | The repo itself |

**Done when:** a spec v0 exists with ten sample programs, including three AI programs.

**You'll learn:** how to describe a language precisely, and how to write down a decision so others understand why it was made.

---

### Phase 1: Language core ✅

**Goal:** a compiler that reads Cairn, finds mistakes with helpful messages, and runs simple programs. The detailed plan is in [`docs/phase-1.md`](phase-1.md).

**Why it matters:** everything else is built on this compiler: the editor support, the playground, the AI features.

**Steps**

| # | Milestone | What it does | Done when | Status |
|---|---|---|---|---|
| M1 | **Syntax** | Lexer and parser for the whole grammar; error messages as text and JSON | All the examples parse, and a syntax error comes back as JSON with its location | ✅ |
| M2 | **Checking** | Finds what each name refers to, checks every type, and checks that every `match` is exhaustive, with a fix that inserts the missing cases | A missing `match` case gives a JSON error with a fix a tool can apply | ✅ |
| M3 | **Code generation** | Turns numbers, functions, variables and control flow into WebAssembly; `cairn build` and `cairn run`; `wasm-opt` when installed | FizzBuzz and Fibonacci compile and run | ✅ |
| M4 | **Incremental** | Remembers each file's results, so re-checking an unchanged file is instant; a large collection of test programs | Re-checking an unchanged file reuses the saved result | ✅ |

**How each milestone was built.** It's worth seeing the pattern, because every milestone follows it:

1. Read how other open-source compilers solved the same problem ([`docs/references.md`](references.md)). For M2's `match` checking, that was the algorithm Rust and Gleam use.
2. Write the code in small steps, with a test for each behaviour.
3. Write down any design choice as a decision record (M3 added [decision 0013](decisions/0013-code-generation.md)).
4. Run an independent review. In M2 and M3, reviewers found crashes on huge inputs, slow cases, and wrong results, which were fixed and turned into tests.
5. List anything left unfinished under "Known gaps" in [`docs/phase-1.md`](phase-1.md), so it isn't forgotten.

**A scope change worth knowing:** the roadmap first said Phase 1 is done when the "two-sum" example runs. Two-sum needs lists and maps, which are Phase 2 work, so that goal moved to Phase 2.

**You'll learn:** tokenising and parsing, type checking, pattern-matching algorithms, the WebAssembly format, writing good error messages, and testing a compiler (including "fuzzing": the M3 reviewers wrote throwaway scripts that generated thousands of random programs and compared each result with a reference).

---

### Phase 2: Heap data on Wasm GC ✅

**Goal:** support the data that lives in memory: records, lists, maps, text, generic types and closures. The detailed plan is in [`docs/phase-2.md`](phase-2.md).

**Why it matters:** Phase 1 only handles simple values: numbers, booleans and strings. Real programs need collections and structured data. After this phase, programs like two-sum and breadth-first search on a grid run.

**Steps**

| # | Milestone | In plain words | Status |
|---|---|---|---|
| M1 | **Objects**: records, classes, enums with data and tuples | `Point(1, 2)` becomes a Wasm GC struct the engine cleans up for us; values print as code and compare by value ([decision 0015](decisions/0015-printing-and-equality.md)); a constructor sets every field before using the object ([decision 0017](decisions/0017-setting-class-fields.md)) | ✅ |
| M2 | **Generics and interfaces** | One `Largest<T>` function that works for `int`, `string` and your own types; a type promises to have certain methods, like `Area()`, and values of different types can be used through that promise | ✅ |
| M3 | **Standard library core** | `Option` and `Result` (the safe replacements for `null` and exceptions) with `?`, `??` and `?.`; `List<T>` as a growable array; string methods and number formats; the checker now knows every member of a list and a string ([decision 0018](decisions/0018-standard-library-core.md)) | ✅ |
| M4 | **Closures and hashed collections** | Functions created inside other functions that remember variables around them, and share the ones that change ([decision 0019](decisions/0019-closures.md)); `Where`, `Select` and `Sort` on lists; `Map`, `Set` and `Deque`, with any value type as a key ([decision 0020](decisions/0020-hashed-collections.md)). Two Sum runs | ✅ |
| M5 | **Bytes** | `Buffer<T>` and `Bytes`: numbers in linear memory that JavaScript reads as a typed array without copying; released by the collector, or at once by `Free()` ([decision 0022](decisions/0022-buffers.md)) | ✅ |

**Done when:** two-sum, BFS on a grid and a linked list run, and bytes reach JavaScript without a copy.

**You'll learn:** how memory and garbage collection work, how objects are laid out, and how generic code is compiled.

---

### Phase 3: Tooling and playground 🚧

**Goal:** make Cairn pleasant to use every day: a formatter, tests, editor support, a website where you can try it, and speed tracking.

**Why it matters:** people judge a language by its tools as much as by the language. Good editor support also helps AI coding agents write correct Cairn.

**Steps**

| # | Step | In plain words |
|---|---|---|
| 3.1 | `cairn fmt` | Formats code one standard way, with no options to argue about |
| 3.2 | `test` blocks and `cairn test` | Tests written next to the code, with readable "expected vs found" output; examples in docs are tested too |
| 3.3 | Highlighting grammars (TextMate and tree-sitter) | Colours for Cairn code in editors and on GitHub |
| 3.4 | `cairn lsp`, the language server | One program that gives every editor errors, quick fixes, types on hover, completion, go to definition, rename |
| 3.5 | Editor packages | VS Code (and Cursor), JetBrains IDEs, Visual Studio, Neovim, Vim, Emacs, Helix, Zed, Sublime Text ([decision 0012](decisions/0012-editor-support.md)) |
| 3.6 | The compiler compiled to Wasm, and a playground page | Try Cairn in a browser with nothing installed |
| 3.7 | Size budget checked in CI | The build fails if hello world grows past 20 KB compressed |
| 3.8 | Benchmarks in CI | Speed compared with TypeScript, Kotlin/Wasm and Rust; a 10% slowdown fails the build |
| 3.9 | Typed holes: `todo()` | Write `todo()` where code isn't written yet; `cairn check` tells you (or an AI agent) the type it needs and which variables have it ([decision 0016](decisions/0016-ai-first-tooling.md)) |
| 3.10 | `cairn mcp` | A server AI coding agents connect to, to ask the compiler for errors, types, definitions and test results instead of guessing |
| 3.11 | A fuzzer for the compiler, and line numbers in panics | The compiler is fed thousands of generated programs to find the ones that pass the check and then fail to build; a crash says which line ([decision 0033](decisions/0033-roadmap-after-phase-3.md)) |
| 3.12 | A benchmark of models writing Cairn | Tasks with hidden tests, given to AI models from more than one company: how often they get it right first time, with and without `cairn mcp` |

**Done when:** five editors, each tested by running it, show highlighting, errors with fixes, and hover types; the playground is live; benchmarks run in CI; an agent fills in a `todo()` using `cairn mcp`; the fuzzer runs in CI; and the website shows how well models write Cairn.

**You'll learn:** how editors talk to language tools (the Language Server Protocol), how formatters work, and how to measure performance fairly.

---

### Phase 4: Runs everywhere

**Goal:** the same Cairn program runs in browsers, Node, Deno, Bun and edge servers, and can talk to JavaScript.

**Why it matters:** a web language has to reach the web page, the network and existing JavaScript libraries.

**Steps**

| # | Step | In plain words |
|---|---|---|
| 4.0 | Multi-file modules | A program can be many files that use each other, and the editor and agent tools follow names across them. A module can hide what a type is made of, and the compiler writes a short summary of what each module offers ([decision 0033](decisions/0033-roadmap-after-phase-3.md)) |
| 4.1 | Support every host | Test on browsers, Node, Deno, Bun and edge workers; check whether Wasmtime's GC support is ready before promising it |
| 4.2 | Hand-written bindings for the DOM, `fetch` and canvas | Cairn code can change a web page or call a web API |
| 4.3 | `JsValue`, the escape hatch | Call any JavaScript when no binding exists yet |
| 4.4 | `async` / `await` on JavaScript promises | Waiting for the network without freezing the program |
| 4.5 | A written list of the v0.1 standard library | What Cairn ships with, decided as a whole and tested by a real program the project builds in Cairn, with one rule for how a function's name says whether it can fail |
| 4.6 | The compiler on npm, and Cairn files in a TypeScript project | Try Cairn with `npx`, and use one Cairn file inside an existing app |
| 4.7 | Cairn's first real library, after this phase | An unofficial typed client for Stripe's payments API, with its key kept secret and its network access limited to one host. Built with Cairn's own generator of clients, which then produces GitHub, Postgres and email clients |

The `.d.ts` importer that was step 4.5 moved to after v0.1 (decision 0033).

**Done when:** a program of several files runs in a browser, in Node, and on an edge worker, and a TypeScript project imports a Cairn file.

**You'll learn:** how WebAssembly and JavaScript call each other, and how asynchronous code works.

---

### Phase 5: Permissions

**Goal:** a function must declare what it's allowed to do (use the network, read files, call an AI model), and both the compiler and the host enforce it.

**Why it matters:** code written by AI, or from a library you didn't write, shouldn't be able to quietly reach the network. This is one of Cairn's main selling points.

**Steps**

| # | Step | In plain words |
|---|---|---|
| 5.1 | `uses Net`, `uses Llm`, `uses Fs` checked by the compiler | A function that fetches must say `uses Net`, and so must everything that calls it |
| 5.2 | Hosts grant capabilities at load time | If the host didn't grant `Net`, a network call is refused while running, even if the compiler was bypassed |
| 5.3 | Workers as actors, with a `Transferable` marker | Run work on other threads safely, passing only data that's safe to pass |
| 5.4 | Budgets on capabilities | Whoever grants a capability can cap the calls and time it gets; going over returns an error instead of running on ([decision 0016](decisions/0016-ai-first-tooling.md)) |
| 5.5 | Record and replay | Save everything a run read from the outside world, then rerun it exactly, as often as you like, without calling the network or a model again |
| 5.6 | `Secret<T>`, and one rule for lambdas | Secrets never print or land in a recording; a function that takes a function uses whatever that function uses ([decision 0033](decisions/0033-roadmap-after-phase-3.md)) |
| 5.7 | An AI preview release | Permissions, one typed model call, tools and replay, released for people to try before the whole AI library exists. Its demonstrations: an agent that cannot delete production data because its client only offers safe operations, and an agent that spends money only up to a limit, using a payment provider's test mode |
| 5.8 | Permissions that name what, not only where; approval by a person | A grant can say "read this table" or "post to this channel", and a risky call can wait for a person's yes |

**Done when:** code without `uses Net` can't fetch: it's a compile error, and a refusal if it's loaded anyway. A recorded run replays identically.

**You'll learn:** capability-based security, and how to design a check that can't be skipped.

---

### Phase 6: AI standard library

**Goal:** typed building blocks for AI programs: ask a model for structured data, give it tools, stream its answers.

**Why it matters:** this is what makes Cairn different from other WebAssembly languages. A model's answer is checked against your types, so you get a `Review` record or a clear error, never a surprise.

**Steps**

| # | Step | In plain words |
|---|---|---|
| 6.1 | JSON Schema from any record or enum | The compiler describes your type to the model automatically |
| 6.2 | `Llm.Ask<T>` | Ask a model a question and get back a `T`, or a typed `ModelError` |
| 6.3 | `[Tool]` functions | Mark a function as a tool the model may call; it runs with that function's permissions |
| 6.4 | Streaming as async streams | Show an answer as it arrives |
| 6.5 | An agent-loop helper | The common "model calls tools until it's done" pattern, ready-made |
| 6.6 | Adapters for several model providers | Switch providers without changing your code |
| 6.7 | Token and money budgets for `Llm` | Cap what a program may spend on model calls, so a runaway agent stops |
| 6.8 | Cairn programs as MCP servers | `cairn serve --mcp` offers a program's tools to any AI agent: typed, sandboxed, permissions declared ([decision 0033](decisions/0033-roadmap-after-phase-3.md)) |
| 6.9 | Tools that fail safely | A crash inside a tool is an error the model sees, not the end of the run; a tool that can write asks first once outside content is in the conversation |
| 6.10 | MCP servers as typed tools | Point Cairn at any MCP server and get typed functions with their permissions |

**Done when:** a tool-using agent with typed output fits in 50 lines.

**You'll learn:** how model APIs, structured output and tool calling work.

---

### Phase 7: Evals and replay

**Goal:** measure how good a prompt is, and test AI code without calling a real model every time.

**Why it matters:** AI answers change. Teams need to know when a change makes answers worse, and tests that call a paid model on every run are slow and expensive.

**Steps**

| # | Step | In plain words |
|---|---|---|
| 7.1 | `eval` blocks | Run a prompt over a dataset of examples and score each answer |
| 7.2 | Record and replay | Save a model's replies once, then replay them in tests: fast, free, repeatable |
| 7.3 | Token and cost report | Each run says how many tokens it used and what it cost |
| 7.4 | Docs as `llms.txt` | Documentation in a format AI coding agents read well |
| 7.5 | Fault-injection replay, and resuming a run | Replay a recording with each outside call failing in turn, to find what breaks; pick a crashed run up where it stopped ([decision 0033](decisions/0033-roadmap-after-phase-3.md)) |
| 7.6 | Expect tests | A test prints a value and the tool writes the expected output into your file; when it changes you see a diff and accept it with one command |

**Done when:** CI runs the evals offline, from recordings.

**You'll learn:** how to evaluate AI systems and how to make tests deterministic.

---

### Phase 8: Packages, docs and release (v0.1)

**Goal:** the first public release: people can install Cairn, share libraries, and read proper documentation.

**Why it matters:** a language nobody else can use is a toy. This phase makes it real.

**Steps**

| # | Step | In plain words |
|---|---|---|
| 8.1 | `cairn add github.com/you/lib@v1.2` | Packages come straight from git, like Go; no package registry to run ([decision 0008](decisions/0008-packages.md)) |
| 8.2 | A lockfile that records permissions | If an upgrade suddenly wants `Net`, it fails until you approve it |
| 8.3 | `cairn publish --npm` | Publish a Cairn library so TypeScript projects can install it from npm |
| 8.4 | Builds cached by content hash | Don't rebuild what hasn't changed |
| 8.5 | A docs site and examples | Learn Cairn without reading the spec |
| 8.6 | Publish `cairn-lang` on crates.io and npm | The official v0.1.0 release |

**Done when:** `cairn-lang` v0.1 is published, a Cairn library installs from npm into a TypeScript project, and someone else builds something with it.

**You'll learn:** dependency management, supply-chain security, and how to ship software to the public.

---

### After v0.1: Phases 9 to 13

These don't block the release, and each needs only the phases it names, so they can happen in any order.

#### Phase 9: Notebook (needs Phase 3)

**Goal:** run Cairn in notebook cells, like Jupyter, with rich displays.

| # | Step |
|---|---|
| 9.1 | A `Display` trait: values show as tables, grids, trees or graphs |
| 9.2 | Each cell compiles to its own module |
| 9.3 | Cells re-run when their inputs change |
| 9.4 | A stop button that actually stops long loops |
| 9.5 | Start as a JupyterLite plugin |

**Done when:** a LeetCode walkthrough runs as a Cairn notebook on GitHub Pages.

#### Phase 10: UI with signals (needs Phase 4)

**Goal:** build web interfaces in Cairn that update the page directly when data changes.

| # | Step |
|---|---|
| 10.1 | Signals and view blocks compiled to direct page updates, like Solid or Leptos |
| 10.2 | Components with typed properties and events |
| 10.3 | Stay a small library inside the size budget |

**Done when:** a to-do app ships in under 100 KB.

#### Phase 11: WebGPU and Rust interop (needs Phases 2 and 4)

**Goal:** use the graphics card from Cairn, and call libraries written in Rust.

| # | Step |
|---|---|
| 11.1 | Typed GPU buffers through `Buffer<T>`; shaders as text first |
| 11.2 | Load Rust libraries compiled to Wasm with `wasm-bindgen` |
| 11.3 | Use WebGPU where the browser has it, with a clear error where it doesn't |

**Done when:** the mesher from the chunkfetti project is called from Cairn and its output drawn with WebGPU.

#### Phase 12: Typed data tables (needs Phase 6)

**Goal:** a small, typed table type for data, deliberately not a full pandas.

| # | Step |
|---|---|
| 12.1 | `Table<Row>` with a schema read from CSV or Arrow |
| 12.2 | Typed filter, group and join |
| 12.3 | Phase 7's eval datasets load as tables |

**Done when:** an eval dataset loads from CSV, and a misspelled column is a type error.

#### Phase 13: Native iOS and Android apps (needs Phase 4)

**Goal:** use Cairn code inside real phone apps whose screens are built with Apple's and Google's own tools.

| # | Step |
|---|---|
| 13.1 | First, check which embeddable Wasm runtime supports Wasm GC, and how to run it on iOS (which doesn't let apps generate machine code) |
| 13.2 | Package Cairn modules as a Swift package and an Android library, each with a small Wasm runtime |
| 13.3 | Generate Swift and Kotlin bindings: records become structs and data classes, `async` becomes Swift async and coroutines |
| 13.4 | Capabilities provided by the app: networking, files inside the app's sandbox, AI model settings |
| 13.5 | Screens stay native: SwiftUI and Jetpack Compose |

**Done when:** a SwiftUI app and a Compose app call the same Cairn function. See [decision 0010](decisions/0010-platform-targets.md).

---

## 7. Your first contribution

A good first contribution is small and well tested. Here's the whole flow, using an imaginary bug: a confusing error message.

1. **Find something to do.** Look at "Known gaps" in [`docs/phase-2.md`](phase-2.md) (or [`phase-1.md`](phase-1.md)), or open issues on GitHub. Ask before starting anything large.

2. **Reproduce it.** Write the smallest `.crn` file that shows the problem and run `cargo run -q -- check` on it.

3. **Find the code.** Error messages contain their code (like `C0204`). Search for it:

   ```bash
   grep -rn "C0204" crates/
   ```

4. **Write a test first** that shows the problem. The easiest kind is a program in [`tests/corpus/`](../tests/corpus/README.md): save the smallest `.crn` file that shows the bug, then run `CAIRN_BLESS=1 cargo test --test corpus` to record what the compiler says now, fix the compiler, and run it again to see the recorded output change the way you expect. For checks the corpus can't express, checker tests live in [`crates/cairn-compiler/tests/check_errors.rs`](../crates/cairn-compiler/tests/check_errors.rs) and code generation tests in `tests/codegen.rs`. Run just your test:

   ```bash
   cargo test --test check_errors my_new_test
   ```

   It should fail. That proves the test catches the problem.

5. **Fix the code** until the test passes, then run everything:

   ```bash
   scripts/check.sh
   ```

6. **Update the docs** if behaviour changed: `docs/errors.md` for error codes, the spec if the language changed (with the maintainer's agreement first).

7. **Commit and push** to the phase branch (or open a pull request into it from your fork), describing what you changed and how you tested it. Then check that CI is green.

---

## 8. When you're stuck

- **A word is unfamiliar:** check [section 2](#2-words-youll-meet).
- **You don't know what the language should do:** the spec in [`spec/`](../spec/README.md) decides. If the spec doesn't say, ask; don't guess.
- **You want to know why something is the way it is:** read the [decision records](decisions/README.md).
- **You want to see how another language solved it:** [`docs/references.md`](references.md) lists which project to study for each part.
- **CI failed:** open the failed check on the pull request page. Usually `cargo fmt` (run `cargo fmt --all`) or a clippy warning (it says the file and line).
- **Tests that run programs are skipped:** install Node.js 22 or later.
- **Something seems broken in the compiler:** that's useful! Write down the smallest program that shows it and open an issue.

Everyone was new once. Asking a question early is always better than spending a day stuck.
