# Phase 5 security audit

23 December 2026. Release v0.0.66, commit 8dfdacb. Done by an independent general-purpose agent, Claude Opus 5.6 (`claude-opus-5-6`), with no context from the phase's work. Effort: `xhigh`, as it was launched (the agent can't see its own setting).

The report below is kept as it was handed back, but for the path of its temporary files. Only the Status column changes, as findings are fixed.

**Result: 5 High, 3 Medium, 3 Low, all Open when it was handed back and all fixed since ([decision 0105](../decisions/0105-what-the-phase-5-audit-changed.md)). The first fixes for six of them didn't hold: see [the review of the fixes](#the-review-of-the-fixes). No Critical.** No code-mode program made a tool call outside its grant. What failed was the budgets around such a program, and the clearing of keys from answers.

## Scope and method

**What was read**
- The code-mode runner: `codemode.mjs`, `codemode-worker.mjs`, the compiler's `codemode.rs`, and parts of `tools.rs`.
- The loader's bindings, http, env and page-kit regions in full; the serve and host regions in part.
- `Std.Secret`, `Std.Env`, `Std.Tools`, and parts of `Std.Http`.
- What changed since the last audited release in `mcp.rs`, `test_cmd.rs`, `project.rs`, `manifest.rs` and `main.rs`; the last two only in part.
- Parts of the npm command, `project.mjs`, and the site's `/sky` function.
- The release, reach and audit workflows, a search of the others for untrusted input and token scopes, and the Action's installer.
- The threat model, SECURITY.md, `promises.md` and decision 0100, treated as claims to break.

**What was run.** The built native command and the unpacked npm package, on Node 24.20 on an Intel Mac. No new build.
- **Compiler:** 41 generated hostile programs, then smaller versions through the runner, `cairn check` and `cairn mcp`.
- **Code mode:**
  - capability redeclaration and shadowing, hidden `extern`s, 11 grant spellings;
  - 8 hostile tool lists;
  - floods of large calls, memory and time budgets, late approvals.
- **Keys:** about 20 programs trying to read a key without `Reveal`; local echo servers on 127.0.0.1; redirects, `Range` and framing headers; one emulated DNS answer.
- **Page kit:** one page in the installed Google Chrome, headless, with its own profile in the scratch folder and names other than 127.0.0.1 blocked.

**Not covered**
- Deno, Bun, workerd, Windows, Firefox and Safari.
- The fuzzer, `cargo test`, and any rebuild. `compiler.wasm` was not compared with the source. The package's JavaScript was, and matches.
- GitHub's and npm's settings, and anything that needs the network.
- `vite.mjs`, `cairn lsp`, the playground beyond its diff, `bench/`, and the editors.

**About the numbers**
- Two of my test builds outlived their time limit and ran for about 8 hours 45 minutes, one reaching 19.6 GB. I stopped both by process id.
- Timings marked † were taken while they ran and may be high. Unmarked runner timings are from before they started or after they were stopped.
- The servers I started are stopped, and the copy is unchanged.

## Findings

| ID | Severity | Where | What, and how to reproduce | Status |
|---|---|---|---|---|
| 5-1 | High | crates/cairn-compiler/src/check/symbols.rs:811-845 (`suggest`, `edit_distance`) | **A few kilobytes of source hang the compiler, and with it the code-mode host.** The "did you mean" search fills a full table of the two names' lengths, with no limit on either. `let aaa…a = 1; Console.Print(aaa…b);` with names of 10,000 letters (20 KB) blocks the host's thread for 6.5 s in `runner.run` with `ms: 1000`. Natively, 20,000 letters took 3.3 GB and 40,000 took 12.9 GB. A source file may be 2 MB. Other routes are below. | Fixed in 0acc20e |
| 5-2 | High | npm/cairn-lang/codemode.mjs:390, 412-414 | **A program kills the host's process, under the default budget and with no call allowed.** `all.push(entry)` keeps every call's `arguments` until the run ends, `record` or not. They are parsed and kept before the call budget is checked. With `budget: { calls: { Tool: 0 } }`, two tasks looping on a 12-million-character argument ended an unmodified Node host in 24 s: `FATAL ERROR: Reached heap limit`, exit 134. | Fixed in 0acc20e |
| 5-3 | High | npm/cairn-lang/codemode.mjs:697 | **`budget.memoryMb` doesn't count `Bytes` or `Buffer`.** Node's `resourceLimits` covers the JavaScript heap, not WebAssembly's linear memory, which a module may grow to 4 GB. A program with nothing granted and the default budget (256 MB) held 2.1 GB in 0.9 s and `finished`. With `memoryMb: 32` it reached 3.1 GB. | Fixed in 0acc20e |
| 5-4 | High | crates/cairn-compiler/src/codegen/runtime.rs:741-748 | **A program that doesn't use `Std.Env` gets answers with the key still in them.** The build then swaps in `secretRules = () => new Map()`, so the host's `secrets` are ignored: nothing is cleared and `Range` isn't refused. With `--secret DEMO=127.0.0.1:8911`, a program with only `Std.Http` that read the service's `/log` printed the key. Adding `Env.Secret("DEMO")` to the same program made it `***`. The native and npm commands both do it. | Fixed in 2d6338f |
| 5-5 | High | loader.mjs:2122 (`authFor`), 2126-2144 (`addForms`, `keyForms`) | **A key sent as `Basic` in one run is readable in the next.** The `Basic` form is hidden only for the user name this same instance sent. Run 1 sends `Auth.Basic("first-run", key)`. Run 2, which does use `Std.Env`, reads `/log` and gets `Basic Zmlyc3Q…`, which decodes to `first-run:<the key>`. Run 1 itself sees `Basic ***`. In a server, each instance in the pool would differ the same way (read, not run). | Fixed in 0acc20e |
| 5-6 | Medium | loader.mjs:1866 (`netFits`), 2145 (`keysFor`) | **A dot after the host's name turns clearing off.** Under plain `Net` with a secret named for `api.example.test`, `http://api.example.test/log` shows `***` and `http://api.example.test./log` shows the key. It is the same host to DNS. Run with a host dispatcher that sent both names to a local server. | Fixed in 2d6338f |
| 5-7 | Medium | loader.mjs:2126 (`addForms`) | **The key's JSON form is missed as common JSON writers write it.** Only JavaScript's own escaping is looked for. A service that writes `+` as `\u002B`, or `<`, `>` and `&` as `\u003c` and so on, gives the key back in one request. The test server imitated .NET's and Go's default encoders as I know them; neither was run. Base64 keys often hold a `+`. | Fixed in 0acc20e |
| 5-8 | Medium | loader.mjs:4053 (`DOM_LOADS`), `refuses` | **`Dom` without `Net` still sends data to another site, so the fix for 4-7 is incomplete.** `mask`, `marker-start`, `clip-path`, `fill` and `cursor` on an SVG element take `url(...)` and aren't on the list. In Chrome with `grant: ["Dom"]`, another origin received `GET /svg-mask?d=session-abc` and four more like it. The page has to hold an inline SVG already, as many do. | Fixed in 0acc20e |
| 5-9 | Low | loader.mjs:1892 (`addressKind`) | **Azure's platform address, 168.63.129.16, counts as public.** A virtual machine there gets configuration from it, so plain `Net` reaches a cloud's own address. I ran the function alone on a list of addresses; no request was sent. | Fixed in 2d6338f |
| 5-10 | Low | loader.mjs:2382 (`httpHeaders`) | **`Content-Length` gives a key's length away.** It is dropped only for compressed answers. An echo of a 27-character key came back as `***` with `content-length: 27`. The threat model says how an answer arrives says nothing of the key. | Fixed in 2d6338f |
| 5-11 | Low | .github/workflows/release.yml:200-204 | **The signing job merges every artifact into one folder by name.** `merge-multiple: true` has no list of what each job may supply. A compromised tool in one build job (`vsce`, for example) that managed to upload a file with another's name could replace it before the checksums are signed. Read only. npm's staging job takes only the `npm` artifact. | Fixed in 2d6338f |

### Details

**5-1, a hang from small input**

SECURITY.md calls input that hangs the compiler a security bug. The threat model admits that checking runs in the host's thread, "bounded by the compiler's limits on nesting", but none of these inputs is nested.

| Input | Size | Host's thread blocked in `runner.run` |
|---|---|---|
| Two names of 5,000 letters | 10 KB | 1.6 s |
| Two names of 10,000 letters | 20 KB | 6.5 s |
| 2,000 names and 2,000 near misses | 105 KB | 8.7 s |
| A record with 1,000 type parameters | 20 KB | 4.5 s, then an error |

- Natively, 1,600 type parameters (34 KB) took 20.7 s to check.
- Five of the 41 native programs passed 60 s †: two with long names, one with 20,000 misspelt names, one with 3,000 type parameters, and one with 60,000 locals.
- A list of 600,000 numbers took 32 s †.
- `cairn mcp` answered nothing else, a `ping` included, for the 3.9 s it spent on one 40 KB file.

A fix needs three things:
1. Skip suggestions for long names, and cap the total work per file.
2. Bound type parameters and locals before the work is done on them.
3. Run the check off the host's thread, under the run's time.

The test should hold each input to a time.

**5-2, the host's heap**

```cairn
uses T.Echo;
let s = "\u{4e00}".Repeat(12000000);
async void Go(string s) uses T.Echo { while (true) { match await T.Echo(s) { Ok(a) => { }, Err(e) => { } } } }
let a = Go(s); let b = Go(s);
await a; await b;
```

- A simpler loop with one awaited call and 10 million characters killed a host with a 1 GB heap in 11 s.
- 200 calls of 10 MB, none awaited, blocked the host for the whole of a 2 s run, so the run's timer couldn't fire on time.

A fix has to refuse a call past its budget, or with oversized arguments, in the worker before it is posted. It should keep arguments only when `record` is set, under a size limit, and cap calls by default.

**5-3, memory**

```cairn
var keep: List<Bytes> = [];
for (var i = 0; i < 20; i++) { let b = Bytes(100000000); for (var j = 0; j < 100000000; j += 4096) { b[j] = byte(1); } keep.Add(b); }
Console.Print(keep.Count);
```

SECURITY.md says code mode's runner limits a program's memory. In a container of 1 or 2 GB, this would end the host. A fix is to have the build used for code mode set the memory's maximum from `memoryMb`, or have the loader refuse to grow past it.

**5-4 to 5-7, a key read without `Reveal`**

Chapter 7 of the spec says a host's secret "is taken out of every answer from a host named for it, whether or not the request carried it: its text, its `Basic` form, and either as JSON or a URL writes it". Each of these four breaks that sentence.

All four need a service that shows what it was sent. For 5-4 to 5-6 that can be an earlier request, the case decision 0100's own review set out to cover. The model writes the program, so it chooses whether `Std.Env` appears, which user name is sent and how the host is spelled.

- **5-4:** keep the secret rules whenever the module binds `cairn:http`.
- **5-5:** look for the key in base64 at each of its three alignments, whatever comes before it.
- **5-6:** drop one trailing dot before comparing a host, for grants and secrets alike.
- **5-7:** match through `\uXXXX` escapes, not a list of spellings.

**5-8, the page kit**

The last audit asked for a list of attributes allowed. The fix is a list of attributes refused, and this is its gap. Without `Net`, any value holding `url(` or a backslash should be refused on every attribute, or only known-safe attributes allowed.

## Since the last audit

**Earlier findings still open**
- **4-7 (Medium)** is marked fixed and isn't fully: see 5-8.
- **4-11 (Low)** is partly closed. SECURITY.md says releases are immutable since 22 December; I couldn't check GitHub. The Action still trusts the release's own `SHA256SUMS`, not the attestation.
- **4-13 (Info)** is mostly closed by `Secret<T>`. A key kept as a `string` is still unprotected, as SECURITY.md says.
- **4-14 (Info)** is partly closed. Release builds now pin the Rust version (1.100.0). The repository's settings weren't checked.
- **4-16 (Info)** is partly closed. Descriptions in generated tool files stay out of `AGENTS.md`; ordinary doc comments still go in.

**What got worse.** Code mode is new, and it puts the compiler inside a host's process. A slow check, once a nuisance at a command line, now stops a server.

**What held up**
- **The tool grant.** No program called a tool it wasn't granted, by redeclaring capabilities, shadowing the server's type, hiding an `extern` or misspelling a grant.
- **Approval.** A yes that came after the run had ended called nothing, and a program that kept busy while a person was asked still ran out of time.
- **Hostile tool lists.** No description, default, format or property name escaped its comment, forged a pin or carried a tag or direction character into what a model is shown.
- **`Secret<T>` inside the language.** Printing, interpolation, containers, panics, JSON, comparison, private fields and pattern matching gave `Secret(***)` or an error.
- **Where a key goes.** Another host, another header, a header written as text, a redirect to another origin and `Range` were all refused or went without the key, in programs that use `Std.Env`.
- **Private addresses.** A name whose DNS answer was this machine was refused, as were the spellings of private and metadata addresses I tried, except in 5-9.
- **The workflows.** Third-party actions are pinned by hash, there is no `pull_request_target`, and write tokens are limited to the jobs that need them.

## The review of the fixes

Added on 23 December 2026, and not part of the auditor's report. Before the fixes were released, another fresh agent with no context from the work tried to break them, on commit 28d4b93. It found eleven faults, one of them new in the fixes. All are fixed in 0acc20e, each with a test, and each of its programs was run again.

| Severity | Of | What | Status |
|---|---|---|---|
| Critical | 5-5, new in its fix | The pattern that looked for a key grew with each user name it was sent under, or with the key. One too long to compile made the engine quote it, key first, in an error `Http.Stream` gave the program. | Fixed in 0acc20e |
| High | 5-3 | Strings of 20 MB, kept and each searched once, ended the host's process in about a second under the default budget. | Fixed in 0acc20e |
| High | 5-2 | One search of a long string couldn't be interrupted: it went on after the run's time, and kept the host from exiting. | Fixed in 0acc20e |
| High | 5-2 | A refusal quoted a property's whole name: a hundred of them left 986 MB with the host. | Fixed in 0acc20e |
| High | 5-3 | Bytes copied to be hashed weren't counted: 5.2 GB in a run given 256 MB. | Fixed in 0acc20e |
| High | 5-1 | Four generic records in 313 bytes, each with fields of larger types of itself, took 23 seconds to check. | Fixed in 0acc20e |
| High | 5-5 | Looking for a key took longer with each user name it had been sent under: 300 names, 8.6 seconds for an answer of 200 KB. | Fixed in 0acc20e |
| Medium | 5-5 | A key was readable in base64 inside base64, and in base64 broken into lines. | Fixed in 0acc20e |
| Medium | 5-8 | A `srcset` with U+FEFF in a host's name was read as an address on the page's own site. | Fixed in 0acc20e |
| Medium | 5-2 | Escaping what a person is shown held the host's thread for 6 seconds. | Fixed in 0acc20e |
| Low | 5-7 | Spellings missed: PHP's, a page's inside JSON, `\x2b`, UTF-16; and a key of backslashes took 39 seconds to look for. | Fixed in 0acc20e |

### The review after that

Another fresh agent, the same day, on commit 9c50e9c. The process per run and the `srcset` rule held against all it tried. What it found is fixed in ec88a43, with a test for each but the last.

| Severity | Of | What | Status |
|---|---|---|---|
| Critical | 5-5, new in the second fix | A piece of an answer that cost too much to read was hidden whole, and reading began afresh after it. A key cut by the end of that piece came out without its start: 22 of 27 characters. | Fixed in ec88a43 |
| High | 5-1 | The limit on types was looked at between questions about types, not inside one: 453 bytes took 38 seconds. | Fixed in ec88a43 |
| Medium | 5-5 | A key of several lines, cut by a piece's end, was given out from the next line on. | Fixed in ec88a43 |
| Low | 5-7 | Too little was kept back for a key escaped twice, and a key with both `é` and `%41` in it was missed in UTF-16. | Fixed in ec88a43 |
| Low | 5-2 | Hashing counted as doing nothing while a person was asked. | Fixed in ec88a43 |
| Low | 5-2 | A host's function that threw something with no words left the wrong ones in `failures`. | Fixed in ec88a43 |
| Low | 5-5 | A long key's answer in many small pieces was slow to read. | Fixed in ec88a43 |
| Low | 5-3 | Read, not run: a process that can't be started for want of file handles made `run` throw. | Fixed in ec88a43 |

### The two before v0.1.0

Both on 24 December 2026, each by a fresh agent told only to break it. The first was given the public 0.0.68. Every attack was run again on the fixed build.

| Severity | What | Status |
|---|---|---|
| Medium | A server's handler could keep one caller's text and give it to the next, behind a lambda, an interface or a call nothing writes. The rule against it (C0295) passed it in silence. | Fixed in ad8db1f ([decision 0116](../decisions/0116-what-cant-be-followed-may-keep-state.md)) |
| Medium | `cairn mcp` read a `cairn.toml` that was a link out of its folder, and quoted that file to the agent. | Fixed in 234ca44 |
| Low | One header in an answer could end a Node server; requests sent halfway were held without a limit; a header a proxy adds switched off the check on forms from other sites. | Fixed in cc4a419 |
| Low | A file of very many cases, members or parameters kept the compiler busy for up to 38 seconds. | Fixed in 62a9d88 |
| Low | `explain(result)` wrote what a terminal obeys. | Fixed in 717b232 |

The second was given what v0.1.0 was going to be.

| Severity | What | Status |
|---|---|---|
| High | C0295 again: a static method an `extend` adds, and a type of another file that the entry file extends, still carried one caller's text to the next. | Fixed in 3467a5c. Its first version could be tricked in ways of its own, found and fixed before it was merged, in bfba161 |
| High, new in a fix | On Node 24, with npm's `undici` 8 loaded, a request went past the host's own proxy. | Fixed in 7695211 |
| Medium | `Instant.Parse` ended the program on a date an `Instant` can't hold, `9999-12-31` among them, and a date may come from anyone. | Fixed in 8b3bb01 |
| Medium | A connector or an interceptor the host had given `fetch` was gone round as well. | Fixed in 7695211 |
| Low | A form from a page of no origin reached a handler; the Vite plugin wrote its types through a link; `createRunner` took a `Map` for "no tools"; `explain` left characters nobody can see. | Fixed in 7695211 |
| Low | `cairn fix` applied fixes that could change or break the program. | Fixed in e01babc |

Between the two, our own tests found that on Node 26 a name leading to a private address wasn't refused at all, in every version until then. It would have been a High. It is fixed in 1b8f960, and the attacks on names run on every Node that CI has.
