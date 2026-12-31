# Security

## Reporting a problem

Report security problems privately through [GitHub's private vulnerability reporting](https://github.com/sanjay-bhat/cairn/security/advisories/new), not in a public issue. You'll get a reply within 3 days.

**How soon it is fixed.** From the day a problem is confirmed, a fixed release is out within:

| How bad | For example | Fixed within |
|---|---|---|
| Critical | An ordinary program gets past its permissions, or reads a key | 7 days |
| High | The same, but something unusual has to be true first; or a stranger can bring a server down | 14 days |
| Medium | Something leaks or breaks, but gives nobody control | 45 days |
| Low | Anything else | 90 days |

Cairn is kept by one person. If a fix can't be ready in time, the notice goes out on the day it was due anyway, with what to do until the fix is there.

**How you hear of one that was fixed:** each gets a [GitHub security advisory](https://github.com/sanjay-bhat/cairn/security/advisories) that says which versions have it, what somebody could do with it, and which release fixes it. It names `cairn-lang`, so once GitHub has reviewed it `npm audit` can say so too. The release's notes link to it. To be told, choose Watch, Custom, Security alerts on the repository's page.

Especially relevant to Cairn:

- **Anything that lets code escape its declared permissions.** A program or package that reaches the network, files or JavaScript without declaring `uses Net`, `uses Fs` or `uses Ffi` is a security bug, even if it needs a compiler bug to do it (decision 0005).
- **Dependencies that gain capabilities without approval** (decision 0008).
- Problems in the `cairn` tool itself, such as path traversal when reading files.
- **Input that crashes or hangs the compiler.** `cairn lsp`, `cairn mcp` and the playground read text from whoever is on the other end. A file that makes any of them crash, never answer, or take memory without limit is a security bug.

## What protects you today, and what doesn't yet

- **A program reaches only what its host grants.** `uses` is checked by the compiler (errors C0261 to C0268, decision 0061), a built module lists what it uses, and `cairn run`, `cairn test` and the loader refuse to start one that declares a capability the run didn't grant (decision 0063). The loader's own modules (`Net`, `Serve`, `Dom`) and the host's globals (`Ffi`) are handed to a program only when the host grants them, whatever the module's own list says. Every value that crosses between Cairn and JavaScript is checked as it is copied: read once, from an object's own properties, never coerced (decisions 0068 to 0071).
- **Who grants depends on what you run.** A single file is granted only what you type after `--grant`, `--secret` and `--model`. A project is granted what its own `cairn.toml` lists, under `[run]`, `[run.secrets]` and `[llm.<name>]`, and `cairn run` doesn't show you the list: whoever wrote the project chose the hosts it may reach and the variables of your environment it may read or send. Read `cairn.toml` before you run a project that isn't yours, as you would the scripts of an npm package. (`cairn mcp`'s tools grant nothing a project asks for.)
- **What each capability gives.** `Net`: requests out, over `http` and `https`, to the hosts a grant names (`Net(api.example.com)`), or to any public one: this machine, private networks and cloud metadata addresses only when named; a caller's headers go on through a redirect to another origin only if they carry no credential, and a trace goes out only to hosts `CAIRN_TRACE_TO` lists. `Serve`: a server on this machine only, answering only to this machine's names at its own port and to names `CAIRN_HOSTS` lists, refusing a form a page on another site could send unasked and a change sent from another origin's page. `Dom`: the page, never a script, an `on...` attribute or a `javascript:` address, and, without `Net`, never an address on another site. `Ffi`: the host's globals, which is everything the host has; grant it only to code you trust.
- **A running program has no time or memory limit unless you give it one.** It can loop for ever and allocate up to 4 GB of buffers. `cairn run --steps <n>` stops one that runs too long. `cairn test`, `cairn mcp` and the playground stop a program that runs too long; `cairn run` without `--steps`, and anything that loads the `.mjs` itself, has to. Code mode's runner limits both ([threat model](docs/threat-model.md)). Don't run code you don't trust with more than it needs.
- **A key can be used without being read** (decision 0100). `Env.Secret` gives a program a `Secret<string>` that shows as `Secret(***)`; the host sends its text only to the hosts named for it, and takes it out of their answers, in the ways of writing it the [threat model](docs/threat-model.md) lists. Reading it needs the capability `Reveal`. A key that signs or seals is held the same way, and used only for what the host named (`crypto:hmac`, `crypto:seal`, `crypto:sign`, decision 0150). A token the program keeps as an ordinary `string` is protected by none of this. A request's query and headers are not logged, and a crash trail holds names and numbers only.
- **A Cairn package may do what your line for it says, and nothing else** (decisions 0146 and 0147). It is compiled with your program, the compiler refuses what the line doesn't allow, and the run holds the package to the hosts, settings, models and folders that the line names, whatever the program itself was granted. `cairn.lock` holds each to a hash of its archive and of every file, a new version waits a week, one that asks for more waits for your yes, and nothing in a package runs when it is fetched. JavaScript that a package brings runs only where your line names the file, and is held to nothing after that. What no line keeps a package from: printing, stopping the program, taking its time and memory, and giving a wrong answer.
- **npm packages a program binds are pinned.** `[modules]` holds each to its version and hash, the lock is read as an allowlist (registry tarballs only, no install scripts, no package anywhere a lock could put one ahead of the pinned copy), and `cairn audit` checks what they bring against npm's advisories, and says whether your code calls the package that has the flaw (decision 0151).
- **Maps and sets hash their keys under a seed the host draws** (SipHash-1-3, decision 0046), so someone who chooses the keys can't predict which collide, and a map can't be made slow that way.
- **Limits.** A source file is at most 2 MB, a file reports at most 200 errors, and the compiler stops with an error (never a crash or a hang) on types, `match`es and generic code built to be enormous. `cairn mcp` reads files and runs tests only under one folder: the one named with `--root`, or the one it was started in, and never a project that reaches outside it; it runs code with nothing granted. Links that lead out of that folder are not followed. Start it in the project's folder, not in your home folder: it warns if you do.

The newest security audit is [docs/audits/phase-8-security.md](docs/audits/phase-8-security.md), with every finding and its status.

## Checking a download

Each release has a `SHA256SUMS` file and a signed statement of where its files were built:

```sh
shasum -a 256 -c SHA256SUMS --ignore-missing
gh attestation verify cairn-vX.Y.Z-macos-arm64.tar.gz --repo sanjay-bhat/cairn \
  --signer-workflow sanjay-bhat/cairn/.github/workflows/release.yml --source-ref refs/heads/main
```

The second command needs the GitHub CLI. It fails unless the file was built by this repository's release workflow, from `main`. Keep the last two options: with `--repo` alone it would also accept a file signed by any other workflow in this repository, on any branch.

Since 22 December 2026 no release tag can be moved or deleted, and the files of releases after v0.0.61 can't be replaced once they are out (GitHub's immutable releases). Earlier releases' files have only the check above.

## Supported versions

Only the latest release gets fixes, so `0.2.x` gets them until there is a `0.3`, and `0.1.x` gets no more ([what v0.2 promises](docs/promises.md)).
