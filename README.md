<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/cairn-lockup-dark.svg">
    <img src="brand/cairn-lockup.svg" alt="Cairn" width="420">
  </picture>
</p>

<h3 align="center">The language your model writes and your product can safely run.</h3>

<p align="center">
  Reads like C#. Behaves like Rust. Compiles to WebAssembly.<br>
  Deeply suspicious of whatever your AI just wrote.
</p>

<p align="center">
  <a href="https://github.com/sanjay-bhat/cairn/releases"><img alt="latest release" src="https://img.shields.io/github/v/release/sanjay-bhat/cairn?include_prereleases&style=for-the-badge&label=release&color=465263"></a>
  <a href="https://github.com/sanjay-bhat/cairn/actions/workflows/release.yml"><img alt="main builds" src="https://img.shields.io/github/actions/workflow/status/sanjay-bhat/cairn/release.yml?branch=main&style=for-the-badge&label=main"></a>
  <a href="docs/promises.md"><img alt="status: v0.2, with written promises" src="https://img.shields.io/badge/status-v0.2-8fb573?style=for-the-badge"></a>
  <img alt="licence: MIT or Apache 2.0" src="https://img.shields.io/badge/licence-MIT%20%7C%20Apache--2.0-2f3946?style=for-the-badge">
</p>

<p align="center">
  <a href="https://cairnlang.ing/play/"><b>Try it in your browser</b></a>&nbsp;&nbsp;•&nbsp;&nbsp;<a href="https://cairnlang.ing/">Website</a>&nbsp;&nbsp;•&nbsp;&nbsp;<a href="spec/README.md">Spec</a>&nbsp;&nbsp;•&nbsp;&nbsp;<a href="https://cairnlang.ing/roadmap/">Roadmap</a>&nbsp;&nbsp;•&nbsp;&nbsp;<a href="https://cairnlang.ing/history/">History</a>
</p>

---

## Your agent writes this

<!-- expect: C0261 -->
```cairn
using Std.Http;

/// Today's weather in `city`, as a sentence.
async Result<string, HttpError> Forecast(string city) {
    let reply = (await Http.Get($"https://api.example.com/weather/{city}"))?;
    return Ok(reply.Text());
}
```

## Cairn says no

```text
$ cairn check weather.crn
error[C0261]: `Forecast` calls `Http.Get`, which uses Net
  --> weather.crn:5:24
   |
 5 |     let reply = (await Http.Get($"https://api.example.com/weather/{city}"))?;
   |                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ uses Net
help: declare it on `Forecast`
 4 | async Result<string, HttpError> Forecast(string city) uses Net {
```

Every function that touches the outside world says so in its signature, `uses Net`, and so does everything that calls it, all the way up. Accept the fix and every caller now admits to the network: `cairn why Net` lists them, and a code review can see at a glance what a change lets the code reach.

The host is just as stubborn. A program starts with nothing granted and gets only what you hand it:

```text
$ cairn run app.crn
error: this program uses `Clock` and `Db`, which this run doesn't grant
help: grant them for this run: `cairn run --grant Clock,Db app.crn`
```

**Want to run a model's programs against your own tools?** The [quick start](docs/quick-start.md) takes ten minutes, and [the threat model](docs/threat-model.md) says what it does and doesn't protect you from.

That's the whole idea. Models write a lot of code, quickly, and you run it with your keys on your machines. Cairn is built so the compiler catches what the model got wrong, and so that when it doesn't, the damage has a ceiling you chose.

## Why another language?

- 🧠 **Made for the one writing it.** Every error has a code that never changes, about two in five come with a fix a tool can apply, which says if it is certain or a guess, and `--format json` hands it all to an agent. Write `todo()` anywhere and the compiler says what fits there: its type, every name in scope, what those types are made of.
- 🔐 **Permissions you can read.** `uses Net`, `uses Db.Read`, checked by the compiler, and refused by the host unless granted. "What's the worst this code can do?" has an answer one line long.
- 🦀 **Rust's habits in C#'s clothes.** No `null`, no exceptions, no forgotten `match` case. `Option`, `Result` and `?`, in syntax you can read on day one.
- 🌍 **One program, every JavaScript host.** It compiles to WebAssembly, and CI runs the same programs on Node, Deno, Bun, Chromium, Firefox, Safari and Cloudflare's workerd. One that waits for something needs a recent one: Node 24.20, or a browser from this year.
- 🤝 **Polite to JavaScript, not trusting.** `extern` bindings check every value that crosses: read once, never coerced, and a `Map` that lies about itself is caught out.
- 🧪 **A compiler that gets attacked daily.** A fuzzer throws 60,000 mangled programs at it every day, and holds it to one promise above all: if `cairn check` says "no errors", the program builds.

## Try it

**In your browser:** the [playground](https://cairnlang.ing/play/) runs the real compiler locally. Nothing you type leaves your machine.

**With npm,** where Node 22 or later is installed:

```bash
npm install --save-dev --ignore-scripts cairn-lang
```

Then `npx --no-install cairn --help`. Keep the `--no-install`: the npm package called plain `cairn` is somebody else's.

That is the same package on macOS, Linux and Windows, on Intel and ARM: it is WebAssembly, so there is nothing to build or download for your machine.

**As one native command:** grab `cairn` for macOS, Linux or Windows from [Releases](https://github.com/sanjay-bhat/cairn/releases) ([how to check the download](SECURITY.md#checking-a-download)), or build it. The downloads are for macOS 11 or later (Apple silicon and Intel), Linux on x64 with glibc, and Windows on x64; anywhere else, use npm or build it. Apple hasn't been asked to notarise the Mac one, so a Mac may refuse a copy that came through a browser: `xattr -d com.apple.quarantine cairn` lets it run, once you have checked it. `cairn run` and `cairn test` need Node too.

```bash
cargo install --locked --git https://github.com/sanjay-bhat/cairn --tag v0.2.0 cairn
```

The tag is the release to build (without one you get whatever `main` holds that minute), and `--locked` builds it with the dependencies it was tested with.

```bash
echo 'Console.Print("hello");' > hello.crn && cairn run hello.crn
```

## A taste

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

<details>
<summary><b>A typed model call</b></summary>

<br>

```cairn
using Std.Ai;

/// How the customer feels about the product.
enum Sentiment { Positive, Negative, Mixed(string Reason) }

record Review(int Stars, Sentiment Sentiment, string Summary);

// The JSON schema sent to the model comes from `Review`, doc comments included.
// The reply is parsed into a Review, or the call returns a typed ModelError.
async Result<Review, ModelError> Triage(string text) uses Llm =>
    await Llm.Ask<Review>($"Classify this product review.\n\n{text}", model: "fast");
```

No schema written by hand, no JSON parsed by hand, and no key in the program: the host names the model, holds its key and says what a run may spend. Tests answer from a recording, so they run offline and cost nothing. [An agent](examples/09-ai-agent-tools.crn) that calls your functions, and asks a person before it changes anything once it has read a stranger's words, is under 50 lines. [An eval](examples/10-ai-eval.crn) scores a prompt over a file of examples, and says whether your change made it better.

</details>

## Honestly, today

The tagline is where Cairn is going. We'd rather tell you which half is already true ([decision 0032](docs/decisions/0032-positioning.md)).

| ✅ Works today | ⏳ Not yet |
|---|---|
| **Code mode:** running a model's program under a grant and a budget, with replay ([quick start](docs/quick-start.md)) | |
| **Asking a model:** a typed answer from Claude or anything that speaks OpenAI's format, a cap on what a run may spend, and tests that answer from a recording ([how](spec/05-ai.md)). Tried on Claude's own API | OpenAI's own API hasn't been tried: that half is tested against stand-ins |
| **Tools, agents and conversations:** a model calls the functions you mark `[Tool]`, a chat remembers and can be saved, a reply can be read as it is written, and the same functions can be offered to other people's agents over MCP ([how](spec/05-ai.md#tools)) | Later: a limit on how long a conversation gets |
| **A database:** SQLite, with SQL checked against your tables when compiling ([a program that remembers](docs/database.md)). A table can say whose its rows are, and a query that forgets to say whose it means doesn't compile ([how](spec/08-databases.md#whose-rows)) | Later: Postgres |
| Records, classes, enums with data, generics, interfaces, closures, `Option`, `Result`, collections, bytes | |
| Programs of many files, with namespaces and `opaque` types | |
| **Files, arguments and piped input:** a program reads and writes in the folders you name and nowhere else ([how](docs/your-own-program.md#files-arguments-and-what-is-piped-in)). On Windows, [one thing isn't held](docs/threat-model.md#a-program-with-files) | |
| **What a run did, and what it cost:** `cairn run --trace calls.jsonl` writes a line for each call of a model, a tool, the database, an address or a file, with nothing in it that anybody asked, was answered or saved ([how](spec/07-runtime.md#what-a-run-did)) | |
| Tests, in the file with the code or beside it | |
| **Evals:** a prompt scored over a file of examples, free in CI from recorded answers; asking the model again says what changed, and whether it is more than chance ([how](spec/05-ai.md#evals)). And tests in which the model has been taken over ([how](spec/05-ai.md#a-model-that-was-taken-over)) | Evals tried on one real model, Claude Haiku 5.5: 100 calls, just over a cent ([what it found](docs/decisions/0134-evals.md#how-we-know)) |
| `async` and `await`, tasks that can't outlive their owner, streams | |
| **Packages:** use a stranger's code without trusting the stranger. It may do what your line for it says, and nothing else, and an update that wants more has to ask ([how](docs/packages.md)) | None on npm yet: the first will be yours |
| `uses` checked by the compiler; a host gives a program only what it granted, down to which hosts it may reach and which keys it may send without reading | |
| HTTP out and in (`Std.Http`), JSON from types, the clock, randomness, platform crypto, a page kit, logs and traces | |
| Calling JavaScript through checked `extern` bindings, TypeScript types, [`cairn-lang` on npm](https://www.npmjs.com/package/cairn-lang) and a Vite plugin | |
| Seven hosts in CI, five tested editors, a language server, an MCP server, a playground | |

Today a program reaches only what its host grants: the network with `Net`, a server on this machine with `Serve`, the page with `Dom`, the host's own globals with `Ffi`. `--steps` stops one that runs too long, and [code mode](docs/quick-start.md) adds budgets for tool calls, output, time and memory. A grant is still a grant: don't hand code you don't trust more than it needs. [SECURITY.md](SECURITY.md) lists what protects you and what doesn't yet, and [what v0.1 promises](docs/promises.md) says what will stay as it is.

<details>
<summary><b>The toolbox</b></summary>

<br>

| Command | What it does |
|---|---|
| `cairn check` | Errors and warnings, as text or as JSON with fixes. No errors means it builds. `--watch` keeps going |
| `cairn run` | Builds and runs with Node.js 22 or later, granting only what `--grant` names |
| `cairn build` | WebAssembly plus a small JavaScript loader. `--release` makes it smaller |
| `cairn test` | `test` blocks and the examples in doc comments, each on a fresh copy of the program |
| `cairn db migrate` | What would change in the project's database, changing nothing. `--apply` copies it first and does all of it or none |
| `cairn db backup` | A copy of the database, safe to make while the program is saving to it |
| `cairn db plans` | The queries that read a whole table to find a few rows, and the index that ends it |
| `cairn add <package>` | A stranger's code, allowed to do nothing until your line for it says so. `update`, `remove` and `fetch` do what they say, and `update` leaves out a version that suddenly wants the network ([how](docs/packages.md)) |
| `cairn publish` | Your own package, on npm. It won't let you call a breaking change a small one |
| `cairn eval` | Your program's questions to a model, scored against the answers you wanted |
| `cairn fmt` | One style, no options, no arguments about tabs |
| `cairn fix` | Applies every fix the compiler is certain of, across a project; leaves the guesses to you |
| `cairn why Net` | The chains of calls behind a capability: what declares it, and everything that reaches it. `cairn why todo` does the same for unfinished code |
| `cairn init --agent` | Writes a project's notes for coding agents into `AGENTS.md`, from the project itself, and keeps them current |
| `cairn lsp` | The language server: errors with quick fixes, hover, rename, completion ([editors](editors/README.md)) |
| `cairn mcp` | The same answers for coding agents, over the Model Context Protocol ([connect one](docs/agents.md)) |

A [GitHub Action](action/README.md) puts each problem on a pull request's diff with its fix, and says what the change does to what the code can reach. A panic names the file, line and column of every frame.

</details>

## Roadmap

| Phase | | Done when |
|---|---|---|
| 0 | Spec and decisions ✅ | Spec v0 with 10 sample programs, 3 of them AI |
| 1 | Language core, incremental compiler, `wasm-opt` ✅ | Numeric programs run; a missing `match` case gives a JSON error with a fix |
| 2 | Heap data on Wasm GC ✅ | Two-sum, BFS on a grid and a linked list run; bytes reach JS without a copy |
| 3 | Tooling, editors, playground, benchmarks ✅ | Five editors tested by running them; the playground is live; benchmarks run in CI; models are measured writing Cairn |
| 4 | Runs everywhere ✅ | A program of several files runs in a browser, in Node and on an edge worker, and a TypeScript project imports a Cairn file |
| 5 | Permissions, code mode and v0.1 ✅ | A newcomer with only the public docs (a fresh agent, decision 0098) installs Cairn from npm, sees a model's program beyond its grant refused before any of it runs, and replays a run |
| 6 | The database, then the AI standard library ✅ | A tool-using agent with typed output in 50 lines |
| 7 | Files, traces, evals and a real application, then `0.2` ✅ | CI runs evals offline from recordings |
| **8** | **Packages** ✅ ← now | You use a stranger's package, and it can do nothing that you didn't allow |
| 9 | Dolmen, the framework for AI services and agents | A real application written in Cairn runs on it, and a route that doesn't say who may call it doesn't compile |

**And 1.0?** When two weeks have gone by without a release that breaks anybody's program. `0.2` broke everything that had to break, in one go, right after Phase 7. Before 1.0 comes `0.3`, after Dolmen has shown what else is wrong. No date, on purpose: [the road to 1.0](docs/road-to-1.0.md) says where it stands. Apps for phones and TVs come after it ([decision 0138](docs/decisions/0138-the-road-to-1-0.md)).

A notebook, a UI framework, WebGPU and a table type used to follow Phase 9. They left the plan ([decision 0130](docs/decisions/0130-phase-9-is-dolmen.md)), and the roadmap says what would bring each one back.

The [full roadmap](https://cairnlang.ing/roadmap/) says what each phase delivers and why; [docs/phase-5.md](docs/phase-5.md) tells how v0.1 was made, [docs/phase-6.md](docs/phase-6.md) how the database and the AI library were, and [docs/phase-8.md](docs/phase-8.md) where the work stands.

## Built by an AI, on a short leash

Most of Cairn is written by an AI agent, with one human making the calls. That sounds reckless, so here are the rules that keep it from being:

- 📜 **Every decision is written down**, with the options it turned down, and never rewritten. [More than a hundred so far](docs/decisions/README.md).
- 🔍 **Independent agents research before anything big**: what C++, PHP, JavaScript, Python, GraphQL, Redis, Lean and others got right, and how they got broken into. [More than twenty reports](docs/research/README.md), and every proposal in them gets a verdict.
- 🥊 **Every milestone is reviewed by a fresh agent** that saw none of the work and is told to break it. It always finds something.
- 🛡️ **Every phase ends with a security audit and a score out of 100** for how far Cairn is from enterprise AI work, on [a scale that doesn't move](docs/audits/README.md). An open critical or high finding means the phase isn't done, and CI says so.
- ✋ **Nothing reaches `main` without the human's approval.** The AI can't merge its own work.

The whole story, mistakes included, is told three ways in the [History](https://cairnlang.ing/history/): for experienced developers, for people new to programming, and as a storybook.

## FAQ

**How do you say it?** Like the pile of stones hikers stack to mark a trail: *kairn*. The logo is one, wearing a haircut.

**Is it ready for production?** For something small that you can replace, yes. v0.2 comes with [written promises](docs/promises.md) about what won't break, and a [threat model](docs/threat-model.md) that says what it doesn't protect you from. It is also young and has one maintainer, and its newest parts, the database and the model calls, have had the fewest eyes on them. Don't hang the company on it.

**Why not just TypeScript or Python?** Use them, and Cairn will fit inside: a TypeScript project already imports a `.crn` file through the Vite plugin, and [the package](https://www.npmjs.com/package/cairn-lang) is on npm. Cairn is for the part of a program you most want a model to write and least want to trust: the part that calls models, tools and the outside world.

**Is this StarkWare's Cairo?** No. Cairo, one letter away, is a language for zero-knowledge proofs and blockchains. Cairn is a language for AI software, compiled to WebAssembly, and it proves nothing: it can check a signature, and later a proof someone else made, and that's it.

**Can my coding agent use it?** That's the point. `cairn mcp` lets an agent check code, ask the type at a position, find definitions and references across a project, see the database's tables without its data, run a snippet with nothing granted, and call a "manager" when it's stuck on an error. The repository also ships two [Claude Code](https://claude.com/claude-code) skills in `.claude/skills/`.

## Read more

- **[Guide](docs/guide.md)**: what Cairn is, setting up, and each phase step by step
- **[Specification](spec/README.md)**: eight chapters, from syntax to databases
- **[Sample programs](examples/)**: eleven programs and a project of several files
- **[Error codes](docs/errors.md)**: every one, and the fix it offers
- **[Editors](editors/README.md)**: VS Code (and Cursor), Neovim, Emacs, Vim and Helix, each tested by running it
- **[Brand](brand/BRAND.md)**: the logo, colours and rules

**Contributing:** see [CONTRIBUTING.md](CONTRIBUTING.md); commit messages decide the release version, so choose your prefix wisely. **Security:** [SECURITY.md](SECURITY.md) says how to report a problem privately. **Licence:** [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer.
