# Contributing to Cairn

## Commit messages decide the version

Every push to `main` becomes a GitHub release with the `cairn` CLI for macOS, Linux and Windows, plus a bundle of the spec.

Before v0.1.0 (the end of roadmap Phase 5, [decision 0096](docs/decisions/0096-v0-1-ends-at-phase-5.md)), every release was a `0.0.x` pre-release. Now the commits decide:

| Commit starts with | Release | Example |
|---|---|---|
| `feat:` | patch while we are at 0.x (0.2.**1**), minor after 1.0 | `feat: parse match expressions` |
| `spec:`, `fix:`, `perf:`, anything else | patch (0.2.**1**) | `spec: scoped capabilities` |
| `chore:`, and nothing else since the last release | none: it goes out with the next | `chore: Bump the cargo group` |
| `feat!:` or a `BREAKING CHANGE:` line | minor while we are at 0.x, major after 1.0 | `feat!: rename Llm.Ask to Model.Ask` |

**What counts as breaking** is what [docs/promises.md](docs/promises.md) says holds ([decision 0108](docs/decisions/0108-additions-belong-in-0-1-x.md)). Some additions do, and need the `!`: a new member on a type that exists (a program may have added one of that name with `extend`, C0211), a new case in a library's enum (a `match` that was complete isn't; one of its errors, whose names end in `Error`, may gain one, [decision 0110](docs/decisions/0110-the-librarys-errors-may-grow.md)), a new field in a library's record, and a new reserved word.

**Naming a version.** A commit can say which version its release is, on a line of its own among the trailers that end its message:

```text
Release-As: 0.1.0
```

It wins over the table. It has to be one version, `x.y.z`, later than the last release, or CI fails and the release stops before anything is built. The newest commit that names one counts, so the next commit puts a wrong one right. v0.1.0 is made this way ([decision 0106](docs/decisions/0106-no-errors-means-it-builds.md)). Never push a tag by hand: it starts no build, and a `v*` tag can't be moved or deleted, so the number would be spent on nothing. `scripts/test-next-version.sh` holds the script to all of this.

**An update that fixes a security problem is a `fix:`,** whoever proposed it, so that it goes out. Dependabot's own title says `chore:`, which makes no stable release ([decision 0112](docs/decisions/0112-small-things-before-v0-1.md)), so change it before merging.

The release notes are those commit subjects, grouped by kind. Under one that breaks something goes its `BREAKING CHANGE:` paragraph, so say there what to write instead. Use `spec:` for changes to the specification or decision records. When a commit undoes or redoes one that hasn't been released yet, so that what the older subject says isn't so any more, end the newer one's message with `Replaces: <the older commit>`, among its trailers: the notes leave the older one out.

**🐸 Kermitted.** Every commit's subject and every pull request's title starts with `🐸 Kermitted` before its type: `🐸 Kermitted feat: parse match expressions`. No exceptions: merges, squashes, amends, reverts and Dependabot's commits get it too, and it can't be changed or turned off. With the hooks on (`git config core.hooksPath .githooks`, which also runs the checks before a push), `prepare-commit-msg` and `commit-msg` add it to every commit, so write the subject as `feat: ...` and the hooks do the rest; write it yourself at the start of a pull request's title. The pre-push hook refuses a commit without it, and the `headers` workflow refuses a pull request whose title or any commit lacks it. `scripts/kermit.sh` spells it, and the release script reads from the type on.

## Branches

| Branch | For | Merges into |
|---|---|---|
| `phase-N` | One roadmap phase, for example `phase-1` | `main`, when the phase is done |
| `phase-N-<task>` (optional) | A milestone or sub-task worth keeping apart, for example `phase-1-m2-checking` | Its `phase-N` branch |
| `<topic>` | Work outside a phase: process, roadmap, docs, for example `process-ide-support` | `main` |

Pushing a branch other than `main` never cuts a release.

**`main` is protected**: nothing reaches it except a pull request approved by the maintainer (the code owner), with CI passing. That holds for everyone, the project's AI agent included. Phase and topic branches have no rules, and the maintainer and the agent push to them directly. Two habits go with that:

- **`main` deploys on every merge**, so a pull request into it holds only work that's ready, with `scripts/check.sh` passing and CI green on the branch it came from.
- **Each milestone gets an independent review** (someone, or a fresh AI agent, who didn't write it) before the work moves on.

Contributors without write access open a pull request from a fork, as usual. When AI agents open pull requests, they do it as the `cairn-claude-agent` GitHub App. A rule against direct pushes to phase branches is saved and will come back when others start contributing.

CI runs on every branch push and pull request. CodeQL scans the Rust code and the workflows on pull requests into `main` and weekly, and Dependabot proposes dependency and action updates weekly. Instructions for AI coding agents are in [AGENTS.md](AGENTS.md).

## Stable releases

- **v0.1.0 is the first stable release**, made at the end of Phase 5 (code mode, published). The `0.0.x` before it were pre-releases. It comes with a statement of what may still change: [docs/promises.md](docs/promises.md).
- **After v0.1.0**, each completed phase merged to `main` is a **stable release**. Its number is what its commits make it: the third goes up when nothing breaks (v0.2.1), and the second when something does (v0.3.0).
- **v1.0.0** comes when the language and standard library are promised not to break. That will be its own decision record.

## Changing the language

1. A change to a decision gets a **new** record in `docs/decisions/` that supersedes the old one. Old records are never rewritten.
2. Update the affected chapters in `spec/`.
3. Update every example in `examples/` that the change touches. The spec is the source of truth: an example that disagrees with it is a bug.
4. If the change moves work between phases, update `docs/roadmap.html`.

The `cairn-spec` Claude Code skill walks through these steps.

## Building and testing

`scripts/check.sh` runs what the parts of CI's `compiler` check run: formatting, lints, every test, the website and its size budgets, the editors, and the checks of the docs. `scripts/check.sh --quick` runs the fast part: formatting, lints, the compiler's and the CLI's own tests, the corpus, and the docs, journal and history checks. On a laptop both hold cargo to four jobs.

```bash
scripts/check.sh --quick
```

The pre-push hook runs the quick check; CI runs everything, every host and two seeds of the compiler fuzzer on each push, and `main` takes nothing that isn't green. Turn the hook on once per clone:

```bash
git config core.hooksPath .githooks
```

The hook needs the `rustfmt` and `clippy` components (`rustup component add rustfmt clippy`). Skip it in an emergency with `git push --no-verify`.

## Licence

Contributions are dual-licensed under MIT or Apache 2.0, like the rest of the project, unless you say otherwise.
