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
