<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/cairn-lockup-dark.svg">
    <img src="brand/cairn-lockup.svg" alt="Cairn" width="420">
  </picture>
</p>

<p align="center"><b>The language your model writes and your product can safely run.</b></p>

<p align="center">
  <a href="https://github.com/sanjay-bhat/cairn/releases"><img alt="latest release" src="https://img.shields.io/github/v/release/sanjay-bhat/cairn?include_prereleases&style=for-the-badge&label=release&color=465263"></a>
  <img alt="status: Phase 4, runs everywhere" src="https://img.shields.io/badge/status-Phase%204%20%C2%B7%20runs%20everywhere-d8b46a?style=for-the-badge">
  <img alt="licence: MIT or Apache 2.0" src="https://img.shields.io/badge/licence-MIT%20%7C%20Apache--2.0-2f3946?style=for-the-badge">
  <img alt="built with Claude" src="https://img.shields.io/badge/built%20with-Claude-d97757?style=for-the-badge">
</p>

<p align="center">
  <a href="https://cairnlang.ing/play/"><b>Playground</b></a> ·
  <a href="https://cairnlang.ing/">Website</a> ·
  <a href="spec/README.md">Spec</a> ·
  <a href="https://cairnlang.ing/roadmap/">Roadmap</a> ·
  <a href="https://cairnlang.ing/history/">History</a> ·
  <a href="https://cairnlang.ing/bench/">Benchmarks</a>
</p>

# Cairn

Yes, another programming language. Hear it out.

Your AI agent writes code faster than you can read it, and then you run that code. On your machine. With your API keys. Cairn is a language built for exactly that arrangement: **easy for a model to get right, and hard for the result to hurt you.**

- It looks like **C#**, so you can read it on day one.
- It has **Rust's** habits: no `null`, no exceptions, no forgotten cases.
- Every function that touches the outside world says so (`uses Net`, `uses Fs`), and the compiler checks it: a call that needs more than its caller declares is an error, with the fix. From Phase 5 the host enforces it too, and "what's the worst this code can do?" gets a one-line answer.
- It compiles to **WebAssembly**, so the same program runs in a browser, on a server and at the edge, inside a sandbox.

## Try it before you believe it

**No install:** the [playground](https://cairnlang.ing/play/) runs the real compiler in your browser. Nothing you type leaves your machine.

**Install:** grab `cairn` for macOS, Linux or Windows from [Releases](https://github.com/sanjay-bhat/cairn/releases) ([how to check the download](SECURITY.md#checking-a-download)), or build it:

```bash
cargo install --git https://github.com/sanjay-bhat/cairn cairn
```

```bash
echo 'Console.Print("hello");' > hello.crn && cairn run hello.crn
```

## What it looks like

This runs today:

```cairn
/// The indices of the two numbers in `nums` that add up to `target`, if there are any.
(int, int)? TwoSum(List<int> nums, int target) {
    var seen: Map<int, int> = [:];          // value -> index
    foreach ((i, n) in nums.Indexed()) {
        if (seen.Get(target - n) is Some(j)) {
            return Some((j, i));
        }
        seen[n] = i;
    }
    return None;
}

test "finds the pair" {
    Assert.Equal(TwoSum([2, 7, 11, 15], 9), Some((0, 1)));
}
```

That `?` after `(int, int)` means "there might be no answer", and the compiler won't let you forget it.

## A compiler that does more than complain

Write `null` out of habit and you get this:

```text
error[C0113]: Cairn has no `null`
  --> errors/C0113-null.crn:2:21
   |
 2 | let name: string? = null;
   |                     ^^^^ absence is `None`
help: use `None`
```

Every error has a code that never changes. About a third carry a fix that a tool can apply without guessing, and `--format json` hands the whole thing to your agent. Not sure what goes somewhere? Write `todo()` and the compiler tells you the type it needs and which names in scope already have it.

## Where it's going

This passes `cairn check` today and runs when Phase 6 lands:

```cairn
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

No schema written by hand, no JSON parsed by hand, and a test that never calls the model.

## The honest part

The tagline is where Cairn is going. Half of it is true today, and we'd rather tell you which half ([decision 0032](docs/decisions/0032-positioning.md)).

| Works today | Not yet |
|---|---|
| Numbers, strings, records, classes, enums, generics, interfaces, closures | Programs in more than one file (Phase 4) |
| `Option`, `Result`, lists, maps, sets, deques, bytes shared with JavaScript | `async`, the network, files (Phase 4) |
| `cairn check`, `build`, `run`, `test`, `fmt` | **Permissions being checked or enforced (Phase 5)** |
| A language server and five tested editors | Model calls, tools, evals (Phases 6 and 7) |
| An MCP server so agents can question the compiler | Packages (Phase 8) |
| A playground, benchmarks, and a fuzzer that attacks the compiler daily | |

That bold one matters. Today `uses` is written down and read, and that's all: nothing checks it and nothing enforces it. What keeps a program contained right now is simpler: it is only given a way to print. [SECURITY.md](SECURITY.md) has the full list of what protects you and what doesn't yet.

## The tools

| Command | What it does |
|---|---|
| `cairn check` | Syntax and type errors, as text or as JSON with fixes. `--watch` keeps going |
| `cairn run` | Builds and runs with Node.js 22 or later |
| `cairn build` | WebAssembly plus a small JavaScript loader. `--release` makes it smaller |
| `cairn test` | Runs `test` blocks and the examples in doc comments, each on a fresh copy of the program |
| `cairn fmt` | One style, no options, no arguments about tabs |
| `cairn fix` | Applies every fix the compiler is certain of, across a project; leaves the guesses for you |
| `cairn why Net` | The chains of calls behind a capability: what declares it, and everything that reaches it |
| `cairn lsp` | The language server: errors with quick fixes, hover, rename, completion ([editors](editors/README.md)) |
| `cairn mcp` | The same answers for coding agents, over the Model Context Protocol ([connect one](docs/agents.md)) |

A [GitHub Action](action/README.md) puts each problem on a pull request's diff with its fix, and says what the change does to what the code can reach. A panic names the file, line and column of every frame. Code the compiler can't build yet gets an error that says so, and names the phase that brings it when one does.

## Roadmap

| Phase | | Done when |
|---|---|---|
| 0 | Spec and decisions ✅ | Spec v0 with 10 sample programs, 3 of them AI |
| 1 | Language core, incremental compiler, `wasm-opt` ✅ | Numeric programs run; a missing `match` case gives a JSON error with a fix |
| 2 | Heap data on Wasm GC ✅ | Two-sum, BFS on a grid and a linked list run; bytes reach JS without a copy |
| 3 | Tooling, editors, playground, benchmarks ✅ | Five editors tested by running them; the playground is live; benchmarks run in CI; models are measured writing Cairn |
| **4** | **Runs everywhere** ← now | A program of several files runs in a browser, in Node and on an edge worker, and a TypeScript project imports a Cairn file |
| 5 | Permissions | Code without `uses Net` can't fetch |
| 6 | AI standard library | A tool-using agent with typed output in 50 lines |
| 7 | Evals and replay | CI runs evals offline from recordings |
| 8 | Packages, docs, **v0.1** | A Cairn library installs from npm into a TypeScript project |
| 9–13 | After v0.1 | Notebook, UI with signals, WebGPU and Rust interop, typed data tables, native iOS and Android apps |

The [full roadmap](https://cairnlang.ing/roadmap/) says what each phase delivers and why. [docs/phase-4.md](docs/phase-4.md) has this phase's milestones.

## How this gets built

Mostly by an AI agent, with one human making the calls. That sounds reckless, so here are the rules that keep it from being:

- **Every decision is written down** with the options it turned down, and never rewritten. There are [37 of them](docs/decisions/README.md).
- **Every milestone is reviewed by a fresh agent** that saw none of the work and is told to break it. It always finds something.
- **Every phase from Phase 4 on ends with two more**: a security audit of the whole project, and a score out of 100 for how far Cairn is from building enterprise AI applications, on [a scale that doesn't move](docs/audits/README.md). A phase with an open critical or high finding isn't done, and CI says so.
- **A fuzzer throws 60,000 mangled programs at the compiler every day** and holds it to one promise above all: if it says "no errors", the program builds.
- **Nothing reaches `main` without the human's approval.** The AI can't merge its own work.

The whole story, mistakes included, is told three ways in the [History](https://cairnlang.ing/history/): for experienced developers, for people new to programming, and as a storybook.

## Read more

- **[Guide](docs/guide.md)**: what Cairn is, setting up, and every phase step by step
- **[Language specification](spec/README.md)**: seven chapters, from syntax to the runtime
- **[Sample programs](examples/)**: eleven complete programs, three of them AI programs
- **[Error codes](docs/errors.md)**: every one, and the fix it offers
- **[Editors](editors/README.md)**: VS Code (and Cursor), Neovim, Emacs, Vim and Helix are tested by running them; Zed, Sublime Text, JetBrains and Visual Studio have drafts or instructions that say so
- **[Brand](brand/BRAND.md)**: the logo, colours and rules

Working on Cairn with [Claude Code](https://claude.com/claude-code)? The repository ships two skills in `.claude/skills/`: **cairn-code** writes Cairn that follows the spec, and **cairn-spec** changes the language the right way.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Commit messages decide the release version, so choose your prefix wisely. Found a security problem? [SECURITY.md](SECURITY.md) says how to report it privately.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.
