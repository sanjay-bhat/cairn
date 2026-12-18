# 0091: What Phase 4's security audit changed

- Status: accepted (v0)
- Date: 2026-12-18

## Context

Phase 4's security audit ([docs/audits/phase-4-security.md](../audits/phase-4-security.md)) found two High findings, five Medium, five Low and four Info in release v0.0.59. The rule for an audit is that every Critical and High finding is fixed, with a test, before the phase's last merge, and a Medium is fixed or given a phase. All seven High and Medium findings are fixed here, with three of the Low ones. Several fixes change what a program, a host or a tool may do, so they are written down as rules, not left in the code.

The maintainer chose one of them: what `Dom` grants without `Net` (4-7).

## Decision

1. **Where a pinned npm package can be** (4-1, 4-10). A lock key is taken only as npm writes one, and the part that names a package can't start with `.` or `_` or be `node_modules`, since no npm package has such a name. Node's resolution finds a package in `node_modules/.cairn/node_modules` or `node_modules/node_modules` ahead of `node_modules`, so a lock that put one there replaced the pinned copy. An entry in a pin's tree with no address must have a plain version, since npm fetches the version as written. `cairn run` runs a program that imports an npm package from a fresh, private `node_modules/.cairn-run-*` folder, and every run or test folder is made new, mode 0700, never one that was already there (4-12).
2. **What a server answers** (4-2). Where the loader listens itself, it answers only a request whose `Host` is this machine's own name at its own port: `127.0.0.0/8`, `[::1]`, `localhost` and names under `.localhost`, which browsers keep on this machine. Any other `Host` gets `421`, so a page whose name was pointed at the machine (DNS rebinding) can't reach the server as its own origin. A request that changes something, sent from a page whose `Origin` isn't one of those names, is refused the same way. Names a proxy in front sends are listed by the host: `CAIRN_HOSTS`, or `serve.hosts`. A worker handed its requests is left to its platform. This brings forward the `Host` and `Origin` checks decision 0072 gave Phase 6's `cairn serve --mcp`, to every server.
3. **The MCP `test` tool** (4-3, 4-9) tests a file of a project only when the whole project is inside the server's folder, as `fill` already held, and runs tests with nothing granted, as `run` and `fill` do: a project's `[test] grant` is its own command's.
4. **State behind a function value** (4-4). A function value inside a top-level record, tuple, option or result counts as state a handler or a `[Tool]` reaches (C0295), since it can be a lambda that changes what it captured. A top-level function value on its own is still followed through its calls by name, so a pure one is no state.
5. **Redirects** (4-5). A redirect to another origin keeps only headers that carry no credential (`accept`, `accept-language`, `content-language`, `content-type`, `user-agent`, the cache and range headers). A key travels in a header of any name, and with no `Secret` yet nothing else says which headers are keys.
6. **`Ffi` is the host's to grant** (4-6). A global binding, and a member of an `extern class` whose constructor is a global, are given to a program only when the host grants `Ffi`, whatever the module's own list of capabilities says. Not granted, the binding is there and stops whatever calls it. The loader's own modules were already given this way.
7. **Credentials a browser sends unasked** (4-8). A `POST` that looks like a form is refused from another site even with an `Authorization` header, when its scheme is one a browser remembers and sends on its own: `Basic`, `Digest`, `Negotiate` or `NTLM`. Only a scheme a page writes itself, such as `Bearer`, says it was sent on purpose.
8. **`Dom` without `Net` points the page only at its own site** (4-7, the maintainer's choice). An attribute that loads or sends to an address (`src`, `href`, `srcset`, `imagesrcset`, `action`, `formaction`, `poster`, `data`, `ping` and the rest) may name the page's own origin, a picture as `data:`, `mailto:` or `tel:`. A `style`, or a `style` element's text, may name no address at all (`url(`, `image-set(`, `@import`, or an escape that could spell one). Another site needs `Net` too. The other choice, saying that `Dom` includes sending data anywhere, would have made a `Dom`-only program no safer than one with `Net`.

## Why

- **The fixes are allowlists.** Each review of milestone 7 found a list of what to refuse with a neighbour it missed, and the audit found two more: the redirect's three dropped headers and a lock's folders. What is kept, or taken, is named instead.
- **The host's word, not the module's.** A module can be made by something other than this compiler, or changed after it was built. What it may reach is decided by the grant, every time.
- **Brought forward where the risk already is.** Decision 0072 left `Host` checks to Phase 6, but servers on developers' machines, the ones DNS rebinding reaches, run now.

## Consequences

- `tests/host/serve-requests.mjs`'s `names` holds the `Host` and `Origin` rules on Node, Deno and Bun; `crates/cairn/tests/http_serve.rs` holds `CAIRN_HOSTS`; `scripts/test-npm.mjs` holds a shadow copy of a pin, in the lock and on disk; `crates/cairn/tests/grants.rs` runs a module with its own list blanked; `tests/host/dom.crn` holds the page kit to its own site in every browser; `tests/corpus/errors/C0295-state-behind-a-function-value.crn` holds the three containers; `crates/cairn/tests/http_client.rs` holds the redirect; `mcp.rs`'s tests hold the `test` tool.
- Anything that sends a Cairn server requests names its port in `Host`, as a browser does: the server benchmark's load and two older tests were changed.
- Spec chapters 3 and 7, `docs/stdlib.md`, `docs/agents.md`, `docs/deploying.md` and SECURITY.md say what changed.

## Open

- The Low finding left: releases that can be changed after they are published (4-11), with what `cairn new edge` and the Action trust of them. The Info findings: `Secret<T>` (Phase 5), supply-chain settings (4-14), and doc comments copied into `AGENTS.md` (4-16).
