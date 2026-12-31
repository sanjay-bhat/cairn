# 0008: Packages come from git as source; no registry for v0.1

- Status: accepted; where packages live, git here, is npm since [0144](0144-phase-8-plan.md)
- Date: 2026-11-28

## Decision

Cairn has its own small package manager, built into the `cairn` CLI, and no registry of its own for v0.1.

- **Source:** `cairn add github.com/you/lib@v1.2` fetches a tagged git commit, the way Go modules work.
- **As source, not binaries:** packages are compiled by the consuming project, which whole-program monomorphisation needs (0004).
- **Manifest:** `cairn.toml` names the package, its dependencies and the capabilities it uses (0005).
- **Lockfile:** `cairn.lock` pins each dependency to a commit hash and records its capabilities. An upgrade that adds a capability fails until the user approves it.
- **Cache:** compiled output is cached by content hash.
- **Publishing to npm:** `cairn publish --npm` produces compiled Wasm, JS glue and `.d.ts` types, so TypeScript projects can use Cairn libraries without knowing Cairn exists.

## Why

- npm and Cargo don't understand Cairn's types or capabilities, so neither can compile generics per project or warn when a dependency starts using the network.
- Running a registry means handling security, name-squatting, abuse and uptime. Git hosting already exists.
- npm is the fastest way to reach TypeScript developers.

## Later

A static index or caching proxy, only if usage justifies it.
