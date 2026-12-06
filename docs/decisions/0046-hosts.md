# 0046: JavaScript hosts for v0.1, one loader, and a host is promised only when CI runs on it

- Status: accepted (v0)
- Date: 2026-12-05
- Amends: [0010](0010-platform-targets.md) (Bun as a v0.1 host, and single executables through it) and [0043](0043-databases.md) (where it lists Bun among the hosts and for SQLite); settles what [0003](0003-memory-wasm-gc.md), [0013](0013-strings.md) and [0022](0022-buffers.md) left open about standalone runtimes

## Context

Phase 4 is "runs everywhere". Until now a Cairn program has run in Node and in a browser, through a loader `cairn build` writes beside the module (decision 0013). Milestones 5 to 7 need to know which hosts are promised, what the loader does on each, and four things earlier records left for this one:

- whether standalone WebAssembly runtimes (Wasmtime) are hosts for v0.1, which decisions 0003, 0013 and 0022 each left open;
- a hash for maps and sets that an attacker can't predict, before a server program reads from the network (the phase's plan);
- where serving HTTP is built, which no phase had (decision 0044);
- what happens on a host that lacks something a program needs.

Checked on 5 December 2026. None of it was run in Cairn's own CI, and the independent review of this record sorted it by how far each claim was traced:

- **Waiting on a JavaScript promise from WebAssembly (JSPI)** was standardised by the WebAssembly group in April 2025.
  - Traced to the vendor: Firefox turns it on by default in 153 (Mozilla's intent to ship), and WebKit's bug to enable it by default is closed as fixed.
  - Reported, and not traced: Chrome 137 (the reviewer cited Chrome's intent to ship from memory, without opening it); Safari 27 as the release that has WebKit's fix; Node from 24.20 (another source says every Node 24, which disagrees); Deno from 2.4.
  - Not confirmed anywhere: Bun, whose engine is Safari's (decision 0003 called it V8-based, which is wrong). One project reports JSPI working in Cloudflare's `workerd`; no source named the setting it needs.
- **Wasmtime** turned WebAssembly GC on by default in version 47, by its release notes. WASI 0.3 from version 46 is reported, not traced. How GC types cross a component's boundary is not settled.

## Options

**Standalone runtimes for v0.1.** Wasmtime now, in Phase 4: a second representation of strings (GC arrays, decision 0013), a runtime library that isn't JavaScript, every binding written twice, and `async` without JSPI. Or JavaScript hosts for v0.1 and standalone runtimes later, as components. Or a spike first.

**Which hosts are named.** Every host the engines suggest should work; or only those a test runs on.

## Decision

Chosen by the maintainer: **JavaScript hosts for v0.1.**

### The hosts

| Host | Promised when |
|---|---|
| Chrome and Firefox | CI runs it in each, headless, at the versions that have what the program uses (below) |
| Safari | CI runs it in Safari itself, on a macOS runner. A WebKit build that isn't Safari doesn't count |
| Node | CI runs it on the supported LTS releases that have it; today's floor of Node 22 stays for programs that don't wait |
| Deno | CI runs the milestone's program on it |
| Edge workers (Cloudflare Workers first) | CI runs it under `workerd` |
| Bun | It has JSPI, and CI runs it |

- **A host is promised only when CI runs on it**, browsers included. Milestone 5 is done when one program with an `await` and a stream in it runs unchanged on each host in CI; a host that isn't in that job is not on the list, whatever its engine suggests. Until then the spec's table says of each host what is promised today: a program that doesn't wait, in a browser and in Node. The versions in the Context are what was reported on that date, and the CI job replaces them with what was run.
- **What a program needs is in the module.** The compiler writes, beside the capabilities (chapter 7), which host features the module uses: waiting (`async`, decision 0047), and later others. **The loader checks them once, when the program starts**, and refuses with one message that names the feature and the versions that have it. Nothing fails halfway through a run for want of a feature.
- **A program that doesn't wait needs none of this**: it runs wherever WebAssembly GC does, as today.

### One loader

- `cairn build` still writes one module and one loader. The loader is the same file on every host: it finds out where it is (a browser, Node, Deno, a worker) and takes what it needs from there. No build flag chooses a host.
- A binding a host doesn't have (the DOM in Node) is absent there. A program that imports it is refused at start on that host, by the same check.

### Standalone runtimes

- **Not in v0.1.** After v0.1, a standalone runtime is reached by building a component: `cairn build --component`, with each capability as an import of the matching WASI interface, so that `uses Net` is `wasi:http`. That is where strings as GC arrays (decision 0013) and releasing buffers without JavaScript (decision 0022) are built, and not before.
- It waits for two things outside Cairn: GC types across a component's boundary, and a WASI release that the runtimes Cairn would name all run.
- Native mobile apps (Phase 13, decision 0010) embed a runtime and need the same work; they follow it.

### A hash nobody outside can predict

- **Each instance of a program hashes with a seed it draws from the host**, the first time it makes a map or a set. `Map` and `Set` keys from a request can't be chosen to collide. (Not at start: an edge worker is reported to refuse random numbers before its first request.)
- **The seed never shows.** Maps and sets keep the order their keys were added (decision 0020), so no program's output, test or recording depends on it, and it needs no capability and is not recorded.
- Built in milestone 5, before milestone 6 gives a program a way to read from the network.

### Serving HTTP

- **Built in milestone 6**, with the other bindings (decision 0048). Milestone 7's template for an edge function can't exist without it, and Phase 6's `cairn serve --mcp` and the framework (decision 0044) need it.
- **A program serves by handing the host a function from a request to a response**, the shape Workers, Deno and Bun already share:

  ```cairn
  uses Serve;

  await Http.Serve(async request => Response.Text($"hello from {request.Path}"));
  ```

- **`Http.Serve` is `async`, and finishes when the host stops serving.** The handler is borrowed for exactly that long (decision 0048), each request is a task that the call owns (decision 0047), and stopping the server cancels the requests in flight.
- **A program is started once it is serving.** The loader's start is over when the entry file's statements have finished or have reached `Http.Serve`, whichever comes first; it doesn't wait for a server to stop.
- **On an edge worker the program starts with the first request.** The worker's own module, which the starter supplies (decision 0049), exports the platform's handler, makes the instance when the first request arrives, runs the entry file as far as `Http.Serve`, and hands that request and the later ones to the handler. Nothing of the program runs before a request, so nothing waits, and no random number is drawn, where a worker doesn't allow it.

- **`Serve` is a capability of its own.** `Net` is reaching out; `Serve` is being reached. A program can have either without the other.
- **The host decides where it listens.** The program names no port and no address, as it holds no database key (decision 0043): on an edge worker the platform calls the handler; on Node, Deno and Bun the loader listens where the host's configuration says.
- The handler is a plain function, with no hidden state, so anything can route to it (decision 0044's rule for the standard library).

## Why

- **JavaScript hosts are where Cairn's users are**: the browser, a server and the edge are all JavaScript engines with WebAssembly GC. Wasmtime now would have cost a second everything for a host nobody has asked for.
- **A promise CI doesn't keep is a guess.** Of the hosts' support for one feature, one version number could be traced to its vendor, four were other people's reports, and for two more hosts there was nothing.
- **Refusing at start, with the reason,** is the rule chapter 3 already has for capabilities, applied to features.
- **The host owning the port, the key and the seed** is one idea: what a program can't name, it can't misuse.

## Consequences

- The spec's table of hosts changes: Wasmtime moves from "to be checked" to "after v0.1, as a component", and Bun from promised to "when it has JSPI". Decision 0010's single executables are Deno's until then.
- Decisions 0013 and 0022 keep their open items for standalone runtimes, now dated after v0.1.
- CI gains a job for each host: headless Chrome and Firefox, Safari on a macOS runner, Node, Deno and `workerd`. Each has to be installable there, and the runner's Safari has to be new enough; if it isn't, Safari stays off the list until it is.
- The loader would grow with every binding, so `cairn build` writes into it only what the module imports (decision 0048). Hello world's budget covers both files (decision 0007), and the loader's own size is reported beside the module's from milestone 5.
- Chapter 3 gains `Serve`.

## Open

- The exact versions of each host, from CI.
- Whether Workers needs a setting for JSPI, and which.
- How a host's configuration says where to listen (with Phase 5's grants).
- WebSockets and server-sent events on `Http.Serve`: with streams (decision 0047), in milestone 6 if the handler shape allows, or after.
