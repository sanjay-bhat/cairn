# Security

## Reporting a problem

Report security problems privately through [GitHub's private vulnerability reporting](https://github.com/sanjay-bhat/cairn/security/advisories/new), not in a public issue. You'll get a reply within a week.

Especially relevant to Cairn:

- **Anything that lets code escape its declared permissions.** A program or package that reaches the network, files or JavaScript without declaring `uses Net`, `uses Fs` or `uses Ffi` is a security bug, even if it needs a compiler bug to do it (decision 0005).
- **Dependencies that gain capabilities without approval** (decision 0008).
- Problems in the `cairn` tool itself, such as path traversal when reading files.
- **Input that crashes or hangs the compiler.** `cairn lsp`, `cairn mcp` and the playground read text from whoever is on the other end. A file that makes any of them crash, never answer, or take memory without limit is a security bug.

## What protects you today, and what doesn't yet

- **A Cairn program can only print.** The loader gives it text and number helpers and nothing else: no files, no network, no `eval`. That is the whole sandbox today.
- **`uses` is declared, not checked or enforced.** The compiler reads `uses Net` and does nothing with it until Phase 5. Don't rely on it yet.
- **A running program has no time or memory limit of its own.** It can loop for ever and allocate up to 4 GB of buffers. `cairn test` and the playground stop a program that runs too long; `cairn run`, and anything that loads the `.mjs` itself, has to. Budgets arrive in Phase 5.
- **Maps and sets hash their keys under a seed the host draws** (SipHash-1-3, decision 0046), so someone who chooses the keys can't predict which collide, and a map can't be made slow that way.
- **Limits.** A source file is at most 2 MB, a file reports at most 200 errors, and the compiler stops with an error (never a crash or a hang) on types, `match`es and generic code built to be enormous. `cairn mcp` reads files and runs tests only under one folder: the one named with `--root`, or the one it was started in. Links that lead out of that folder are not followed. Start it in the project's folder, not in your home folder: it warns if you do.

## Checking a download

Each release has a `SHA256SUMS` file and a signed statement of where its files were built:

```sh
shasum -a 256 -c SHA256SUMS --ignore-missing
gh attestation verify cairn-vX.Y.Z-macos-arm64.tar.gz --repo sanjay-bhat/cairn \
  --signer-workflow sanjay-bhat/cairn/.github/workflows/release.yml --source-ref refs/heads/main
```

The second command needs the GitHub CLI. It fails unless the file was built by this repository's release workflow, from `main`. Keep the last two options: with `--repo` alone it would also accept a file signed by any other workflow in this repository, on any branch.

## Supported versions

Until v0.1.0, only the latest pre-release gets fixes.
