# Contributing to Cairn

## Commit messages decide the version

Every push to `main` becomes a GitHub release with the `cairn` CLI for macOS, Linux and Windows, plus a bundle of the spec.

**Until v0.1.0** (the end of roadmap Phase 8), every release is a `0.0.x` pre-release: the patch number goes up whatever the commit type. v0.1.0 is tagged by hand when Phase 8 is done.

**From v0.1.0:**

| Commit starts with | Release | Example |
|---|---|---|
| `feat:` | minor (0.**3**.0) | `feat: parse match expressions` |
| `spec:`, `fix:`, `perf:`, anything else | patch (0.2.**1**) | `spec: scoped capabilities` |
| `feat!:` or a `BREAKING CHANGE:` line | minor while we are at 0.x, major after 1.0 | `feat!: rename Llm.Ask to Model.Ask` |

The release notes are those commit subjects, grouped by kind. Use `spec:` for changes to the specification or decision records.

## Branches

Nothing is committed straight to `main`.

| Branch | For | Merges into |
|---|---|---|
| `phase-N` | One roadmap phase, for example `phase-1` | `main`, through one pull request when the phase is done |
| `phase-N-<task>` | One milestone or sub-task of a phase, for example `phase-1-m2-checking` | Its `phase-N` branch, through a pull request |
| `<topic>` | Work outside a phase: process, roadmap, docs, for example `process-ide-support` | `main`, through a pull request |

Pushing a branch other than `main` never cuts a release.

**Pull requests into `main` need an approval from the code owner** ([@sanjay-bhat](https://github.com/sanjay-bhat), see `.github/CODEOWNERS`) and the `compiler`, `spec` and CodeQL checks. Since every merge into `main` deploys, nothing ships without the maintainer's review.

**Pull requests into a `phase-N` branch need no approval.** They need `compiler` and `spec` to pass and an independent review whose findings are fixed, and they merge with a merge commit. The branches take no direct pushes (the "Phase branches" ruleset). Everything in a phase is reviewed by the maintainer once more when the phase merges into `main`.

GitHub doesn't let anyone approve their own pull request, so AI agents open theirs as a separate GitHub App, `cairn-claude-agent`, and the maintainer approves the ones into `main` like anyone else's. A pull request into `main` opened from the maintainer's own account can only be merged with the admin bypass.

CI runs on every branch push and pull request. CodeQL scans the Rust code and the workflows on pull requests into `main` and weekly, and Dependabot proposes dependency and action updates weekly. Instructions for AI coding agents are in [AGENTS.md](AGENTS.md).

## Stable releases

- **Until v0.1.0** every push to `main` is a `0.0.x` **pre-release**. Nothing is stable yet: the language can still change in incompatible ways.
- **v0.1.0 is the first stable release**, tagged when Phase 8 (packages, docs and release) is done.
- **After v0.1.0**, each completed phase merged to `main` is a **stable minor release** (v0.2.0, v0.3.0, ...). Fixes merged between phases are patch releases.
- **v1.0.0** comes when the language and standard library are promised not to break. That will be its own decision record.

## Changing the language

1. A change to a decision gets a **new** record in `docs/decisions/` that supersedes the old one. Old records are never rewritten.
2. Update the affected chapters in `spec/`.
3. Update every example in `examples/` that the change touches. The spec is the source of truth: an example that disagrees with it is a bug.
4. If the change moves work between phases, update `docs/roadmap.html`.

The `cairn-spec` Claude Code skill walks through these steps.

## Building and testing

`scripts/check.sh` runs exactly what CI runs: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and a check that every example is listed in `spec/README.md`.

```bash
scripts/check.sh
```

Turn on the pre-push hook once per clone, so a push never cuts a release that fails CI:

```bash
git config core.hooksPath .githooks
```

The hook needs the `rustfmt` and `clippy` components (`rustup component add rustfmt clippy`). Skip it in an emergency with `git push --no-verify`.

## Licence

Contributions are dual-licensed under MIT or Apache 2.0, like the rest of the project, unless you say otherwise.
