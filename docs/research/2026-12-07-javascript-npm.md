# Research E: what Cairn's JavaScript boundary can learn from JavaScript, Node and npm

- Date: 2026-12-07
- By: an independent security research agent, read-only, asked by the maintainer
- Asked: what vulnerabilities and failure modes of JavaScript, TypeScript, Node.js and the npm ecosystem should Cairn learn from, especially where Cairn programs call JavaScript and are called from it?
- Status of each proposal: [README.md](README.md)

This is the agent's report as it was handed back, unedited except that the path of its scratch folder is left out. It is a model's output: its sources were found by the agent and, where it says it opened them, read by the agent alone. Two of its findings were checked against the compiler the day it came back, and held: with `Object.prototype.grant` set to `["Db", "Clock"]`, the loader ran `run/uses.crn` with no grant passed; and the loader's number pattern took 110 ms, 442 ms and 1.8 s on 5,000, 10,000 and 20,000 digits followed by a letter.

---

# What Cairn's JavaScript boundary should learn from JavaScript, Node and npm

An independent read-only review. I edited nothing in the repository. My throwaway programs are in the session's scratchpad. I ran them with `./target/debug/cairn check|run|build` and Node 24.20.

**What I read:** AGENTS.md; spec chapters 3 and 7; decisions 0046, 0048, 0049 and 0063; docs/phase-4.md (rows M6 and M7); docs/research/README.md; all of `loader.mjs`; the CI and release workflows.

## Four bugs I reproduced against today's build

1. **Prototype pollution grants capabilities.** The loader reads `options.grant` from a plain object, so a value inherited from `Object.prototype` counts as a grant.
   - Setup: `Object.prototype.grant = ["Db","Clock"]`, then `instantiate()` with no options. A gap in some other library's merge function is enough to write that line.
   - Result: `tests/corpus/run/uses.crn` started and ran. Run normally, it is refused with exit 2.
   - Same route swaps the program: `Object.prototype.bytes = <other.wasm>` made `run()` (the `node app.mjs` path) run a different module.
   - Files: `pollute.mjs`, `swap.mjs`.
2. **Raw exports coerce silently.** `instantiate()` returns `instance.exports`, and `call(name, ...args)` passes its arguments straight through.
   - For `public int Add(int a, int b)`: `Add(2**32+1, 0)` gives 1, `Add(1.9, "2")` gives 3, and a `{valueOf}` object runs JavaScript in the middle of the call.
   - For `public long Big(long a)`: `Big("123")` gives 123n, `Big(2n**64n+5n)` gives 5n, `Big(true)` gives 1n.
   - File: `coerce2.mjs`.
3. **A `Bytes` view exposes the whole linear memory.** `view(exports, Small())` has length 2, but its `.buffer` is all 65,536 bytes. Through it I read the bytes of a *different* `Bytes` (`"api-key-sk-123"`), and could have written to them. Decision 0049 says extern uses "the same mapping, the other way", so an npm module given any `Bytes` would get this too. File: `bytes-host.mjs`.
4. **ReDoS in `double.Parse`.** The loader's `parse_ok` regex `^[+-]?(\d+\.?\d*|\.\d+)…$` is quadratic.
   - Timings: 10k digits plus "x" took 445 ms, 20k took 1.8 s, 40k took 7.3 s.
   - `cairn run redos.crn` on 60,000 characters took 16.8 s.
   - `(?:\d+(?:\.\d*)?|\.\d+)` accepts the same strings and parsed 1M characters in 6 ms.
   - Once `Http.Serve` exists, this is a denial of service from one request body.

## Proposals, strongest first

### 1. The loader reads only what it was given
- **Weakness:** prototype pollution. Example: `merge({}, JSON.parse('{"__proto__":{"isAdmin":true}}'))`. Lodash's `defaultsDeep` had it (CVE-2019-10744, from memory). *Silent Spring* (USENIX Security 2023) found 11 "universal gadgets" in Node core leading to remote code execution, with exploits in the npm CLI, Parse Server and Rocket.Chat (opened: https://www.usenix.org/conference/usenixsecurity23/presentation/shcherbakov).
- **In Cairn (loader change):**
  - Read every option as `Object.hasOwn(options, k) ? options[k] : undefined`.
  - Build the import objects (`cairn`, `"wasm:js-string"`, and M6's modules) with `Object.create(null)`.
  - Take `modules` as a `Map`, or only its own keys. With a plain `{}`, a module named `constructor` or `toString` today resolves to `Object` or `Object.prototype.toString`.
  - Freeze what `instantiate` returns.
  - Add a CI test that pollutes `grant`, `module`, `bytes`, `output` and `modules` and expects the refusal to hold.
- **Why it helps the line:** the grant is the host's decision (0063). Inherited state must not be able to make it.
- **Cost:** about 20 lines. Touches 0063 and 0048.
- **When:** now, before M6 adds `modules`.
- **Verdict:** adopt, high confidence.

### 2. The crossing never coerces and never reads twice
- **Weaknesses:**
  - `ToInt32` and `ToBigInt64` wrap and run `valueOf` and `Symbol.toPrimitive` (reproduced above).
  - A getter or Proxy can return one value to the check and another to the copy.
  - The native JS String Builtins trap on a non-string (opened: https://github.com/WebAssembly/js-string-builtins/blob/main/proposals/js-string-builtins/Overview.md), but the loader's polyfill `concat: (a,b)=>a+b` coerces instead. So the same value behaves differently from host to host.
- **In Cairn:**
  - Every value crossing in either direction (exported functions, `call`, an `extern`'s result, arguments to a callback) goes through generated checks that use only `typeof`, `Number.isInteger` and range tests, and `typeof v === "bigint" && BigInt.asIntN(64, v) === v` for `long`.
  - Each property is read exactly once into a local, then checked and copied from that local.
  - Arrays are read by index up to a `length` read once, never with `for…of` (which runs a user iterator).
  - Raw `instance.exports` stops being returned, or is renamed `unchecked`.
  - An `extern` returning `int` is wrapped so that `"5"` becomes a wrong-shape `Err`, not 5:
  ```cairn
  [Js("count", module: "shapes")]
  extern Result<int, JsError> Count(string kind) uses Dom;
  ```
- **Why it helps the line:** decision 0049 promises "Cairn code never sees a value that isn't its type". Today the raw path breaks that, and only a single read makes a check mean anything.
- **Cost:** wrapper generation in codegen. Touches 0048 and 0049.
- **When:** M6 (extern results), M7 (exports). Settle before M6.
- **Verdict:** adopt, high confidence.

### 3. Coming in, own data properties only, and no `__proto__` fields
- **Weakness:** `obj.Coupon` on `{}` returns a polluted `Object.prototype.Coupon`. The typical gadget is an optional field that inherits a value.
- **In Cairn:** for the binding in item 2's form, `record Order(List<Item> Items, string? Coupon)`:
  - A field is present only if `Object.hasOwn`, so an inherited `Coupon` is `None`.
  - Accessors are read once (item 2).
  - A record field named `__proto__` on a type that crosses is a compile error. `cairn run proto.crn` accepted `record Order(int __proto__, string constructor, string toString)`; copied out with `o[k] = v`, that field would vanish or reset the object's prototype.
  - Objects going out are built with `Object.defineProperty`, or with literals whose keys are computed.
- **Evidence for and against existing choices:** this strengthens 0049's choice of JavaScript `Map` for maps (a key `"__proto__"` is safe there; I checked that a Cairn `Map` holds it fine). It also strengthens B-M16's decline: records with real prototypes are more surface for this.
- **Cost:** small. Touches 0049.
- **When:** M6.
- **Verdict:** adopt, high confidence.

### 4. `Bytes` handed to an `extern` are copied
- **Weakness:** a typed array's `.buffer` is the whole memory (reproduced above). npm code that receives one can read other buffers, and later the plaintext a `Secret<T>` was opened into. Writing to it can corrupt Cairn's allocator.
- **In Cairn:** in the declaration below, the JavaScript receives `pixels.slice()`, and a result is copied in. Sharing without a copy stays only for the embedding host (`view`/`live`, decision 0023), which already holds the instance. If a binding really needs zero-copy, it would take an explicit attribute plus `Ffi`.
  ```cairn
  [Js("draw", module: "canvas-confetti")]
  extern void Draw(Bytes pixels) uses Dom;
  ```
- **Why it helps the line:** "the host vouches" (0048) should cover what a module claims to do, not every byte the program holds.
- **Cost:** one copy for each extern call. Amends 0049's "the same mapping, the other way".
- **When:** settle before M6.
- **Verdict:** adopt, high confidence.

### 5. The import object is the grant, and the module is pinned
- **Weakness:** the loader compares grants with a custom section the module writes about itself. It also reads only the first `cairn.uses` section and ignores any duplicates. A tampered `.wasm` (a CDN, or a bad deploy) declares whatever it likes. Nothing ties the loader to its `.wasm`, so it behaves like a `<script src>` without SRI.
- **In Cairn:**
  - Put each capability's host functions in their own import namespace (`cairn.net`, `cairn.dom`, …) and add a namespace only when it is granted. A module that imports `Net` without the grant then fails to link, whatever its section says.
  - Refuse a module that has more than one `cairn.uses` or `cairn.needs` section.
  - `cairn build` embeds the module's SHA-256 in the loader, which checks it with `crypto.subtle.digest` before compiling. This applies when the loader reads the `.wasm` itself; a host that passes `module` is trusted.
- **Why it helps the line:** chapter 3's claim that a program without `Net` "doesn't import any network function" becomes something the engine enforces.
- **Cost:** codegen import grouping and one async digest. Touches 0046, 0048 and 0063.
- **When:** namespaces before the first M6 binding; the hash in M6 or M7.
- **Verdict:** adopt, high confidence (namespaces), medium (hash).

### 6. Parsing in linear time: no backtracking regexes on input
- **Weakness:** bug 4 above. Cloudflare's global outage of 2 July 2019 was one backtracking regex (memory: https://blog.cloudflare.com/details-of-the-cloudflare-outage-on-july-2-2019/). V8 added an opt-in non-backtracking engine for this reason (memory: https://v8.dev/blog/non-backtracking-regexp).
- **In Cairn:**
  - Fix the regex now.
  - Add a corpus timing test: 1 MB of digits plus "x" must parse in under 100 ms.
  - Chapter 5's `[Pattern("regex")]` should be specified as linear-time syntax (no backreferences or lookaround) and checked by an engine compiled into the module, never by host `RegExp` running on model output or a request.
- **Cost:** tiny for the fix. The pattern engine adds size (decision 0007).
- **When:** the fix immediately; the pattern rule before Phase 6 schemas.
- **Verdict:** adopt, high confidence.

### 7. Input never panics: decoding has limits, and `long` comes from source text
- **Weaknesses:**
  - Deep JSON makes recursive conversion overflow the stack. The loader turns that into a panic, and a panic ends the instance (0047): one request ends the server.
  - `JSON.parse("9007199254740993")` silently gives `…992`. TC39's JSON.parse source-text access is Stage 4 and gives a reviver `context.source` to recover the exact digits (opened: https://github.com/tc39/proposal-json-parse-with-source).
  - Workers do not reset an isolate's globals between requests (opened: https://developers.cloudflare.com/workers/reference/security-model/). That supports D-1.
- **In Cairn:**
  - Typed decoding (`Std.Http` body as a typed value, an `extern`'s result) converts iteratively, with default limits on depth, size and items that return `Err`, never a panic.
  - A JSON number into `long` or `decimal` is read from its source text. Into `int`, a fraction or a value out of range is `Err`.
- **Cost:** moderate. Touches 0049, B-M13 and D-1.
- **When:** M6 with `Std.Http`.
- **Verdict:** adopt, high confidence.

### 8. `[modules]` entries are pinned, aged and checked for existence
- **Weaknesses:**
  - The debug/chalk compromise (8 Sept 2025): a maintainer was phished through a look-alike `npmjs.help`, and the payload ran *in browsers*, hooking wallet traffic. Secondary reporting says it was live about 13:16–19:59 (search results only, e.g. https://www.stepsecurity.io/blog/20-popular-npm-packages-compromised-chalk-debug-strip-ansi-color-convert-wrap-ansi).
  - The Shai-Hulud worm (opened: CISA, https://www.cisa.gov/news-events/alerts/2025/09/23/widespread-supply-chain-compromise-impacting-npm-ecosystem; GitHub, https://github.blog/security/supply-chain-security/our-plan-for-a-more-secure-npm-supply-chain/): post-install scripts stole tokens and republished other packages; over 500 were removed.
  - event-stream 2018: a new maintainer added `flatmap-stream@0.1.1`, whose payload decrypted only inside one app (opened: https://github.com/dominictarr/event-stream/issues/116).
  - Package hallucination: at least 5.2% of packages suggested by commercial models and 21.7% by open models do not exist, with 205,474 unique invented names (opened: https://arxiv.org/abs/2406.10279).
- **In Cairn (tooling):**
  - A `[modules]` line names a version and an `integrity` hash, and `cairn check` holds `node_modules` to it.
  - When an agent or `cairn add` adds a module, it confirms the package exists on the registry, is older than a cooldown (pnpm's `minimumReleaseAge`, from search results), has provenance, and has no install scripts.
  - The `reach` Action shows a new module next to a new capability.
  - Example entry:
  ```toml
  [modules]
  "canvas-confetti" = { npm = "canvas-confetti", version = "1.9.3", integrity = "sha512-…" }
  ```
  *(illustrative values)*
- **Evidence for existing rows:** strengthens B-M10, still "To validate". It is also the [modules] half of the hash-pinning idea in A-S7.
- **Cost:** a registry query in the tool, offline-tolerant. Touches 0063 and 0008.
- **When:** pinning in M6; the registry checks in M7 (`cairn init --agent`).
- **Verdict:** adopt, high confidence.

### 9. `cairn run` and `cairn test` start Node or Deno under the host's own permissions
- **Weakness:** a `[modules]` package runs as ordinary JavaScript; its binding's `uses` is only a claim. Node's permission model is stable, covers files, child processes, workers, addons, WASI, FFI and network (`--allow-net`), and calls itself a "seat belt" that gives no guarantees "in the presence of malicious code". Symbolic links and file descriptors already open get past it (opened: https://nodejs.org/api/permissions.html). Deno says to treat `--allow-run` and `--allow-ffi` "as equivalent to `--allow-all`" (opened: https://docs.deno.com/runtime/fundamentals/security/).
- **In Cairn:**
  - `cairn run` starts Node with `--permission --allow-fs-read=<project, the .wasm, listed modules>` and adds `--allow-net` only when `Net` is granted. It never adds child processes, addons or FFI. Use `--permission-audit` while this is introduced.
  - `cairn test` does the same with its own grants.
- **Why it helps the line:** this is the only layer that limits extern code's capabilities on a server. It is honest defense in depth, not a sandbox.
- **Cost:** version detection. A Node older than the floor runs without the flags and says so. Touches 0063.
- **When:** M6.
- **Verdict:** adopt, medium confidence.

### 10. Release hygiene for `cairn-lang` on npm
- **Weaknesses:**
  - ua-parser-js 0.7.29, 0.8.0 and 1.0.0 were published through a hijacked account; "any computer that has this package installed or running should be considered fully compromised" (opened: https://github.com/advisories/GHSA-pjwm-rvh2-c87w).
  - Provenance does "not guarantee the package has no malicious code" (opened: https://docs.npmjs.com/generating-provenance-statements).
- **In Cairn (CI change):**
  - In the npm package settings, require 2FA and refuse tokens, so trusted publishing is the only route.
  - A publish job installs nothing.
  - Add `--ignore-scripts` to `npm ci` in `release.yml`'s `vscode` job and `ci.yml`'s two editor jobs: they run dependency install scripts today, and `ci.yml`'s hosts job already avoids that.
  - Document `npm audit signatures` for users.
- **Evidence:** strengthens B-S11.
- **Cost:** small. Touches 0049.
- **When:** M7, but the `--ignore-scripts` change now.
- **Verdict:** adopt, high confidence.

### 11. A page that loads Cairn passes a strict CSP and Trusted Types
- **Facts:** `'wasm-unsafe-eval'` allows WebAssembly without `eval` (opened: MDN, https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/script-src). Trusted Types is Baseline 2026 (opened: https://developer.mozilla.org/en-US/docs/Web/API/Trusted_Types_API).
- **In Cairn:**
  - CI's browser job serves a page under `script-src 'self' 'wasm-unsafe-eval'; require-trusted-types-for 'script'` and runs the corpus.
  - `Std.Dom` has no member that takes a `string` into an HTML or script sink: text goes to `textContent`, and markup only through a type built by a sanitizer.
- **Evidence:** strengthens A-M15 ("model text is not markup").
- **Cost:** small. Touches 0048 (`Std.Dom`).
- **When:** M6.
- **Verdict:** adopt, high confidence.

### 12. The loader captures the built-ins it relies on, and works after `lockdown()`
- **Weakness:** the debug/chalk payload patched page globals such as `fetch`. The loader calls `fetch`, `crypto.getRandomValues` (the hash seed), `WebAssembly.*` and `Promise.prototype.then` late, at use time. It also sets the global `Error.stackTraceLimit`.
- **SES:** SES `lockdown()` freezes the shared built-ins; its README lists reentrancy and availability as limits (opened: https://github.com/endojs/endo/blob/master/packages/ses/README.md).
- **In Cairn:** bind those built-ins once when the loader module is evaluated, and test in CI that the loader runs after SES `lockdown()`. This helps only when the loader loads before hostile code; say so in the docs.
- **Cost:** small. Touches 0046.
- **When:** M6.
- **Verdict:** adopt, medium confidence.

### 13. A rule for re-entering the program
- **Weakness:** a host callback invoked synchronously from Wasm can call back into the instance. The loader's `call` resets task globals (`cairn.task`…) when it is entered.
- **What I tested:** a re-entering `output.print` on an async program in `host-re.mjs`. It ran correctly, so this is a rule to write, not a bug I found.
- **In Cairn:** while a synchronous `extern` call is running, only the borrowed callbacks it was given may enter the instance; anything else throws.
- **Cost:** a depth counter. Touches 0048.
- **When:** M6.
- **Verdict:** adopt, medium confidence.

### 14. Compartments for npm modules
- **Source:** LavaMoat enforces a per-package policy on globals through SES compartments and turns install scripts off by default (opened: https://github.com/LavaMoat/LavaMoat).
- **In Cairn:** `cairn run --confine` loads each `[modules]` package in a Compartment endowed only with what its bindings' `uses` imply (no `fetch` unless `Net`). Phase 8's lockfile is the policy.
- **Cost:** an SES dependency, which conflicts with "no dependencies" (0049), so it would be optional.
- **When:** Phase 8.
- **Verdict:** adopt later, low–medium confidence.

### 15. The lockfile: sources match the manifest, and advisories are filtered by reachability
- **Weaknesses:**
  - Lockfile injection: one changed `resolved` entry pointing to an attacker's tarball passes review, because lockfile diffs are collapsed and unread (opened: Liran Tal, 2019, https://snyk.io/blog/why-npm-lockfiles-can-be-a-security-blindspot-for-injecting-malicious-modules/).
  - `npm audit` noise (memory: https://overreacted.io/npm-audit-broken-by-design/).
- **In Cairn:**
  - `cairn check --locked` regenerates the lockfile from the manifest and refuses one that differs: a different source URL, or a change of publisher or provenance that wasn't approved.
  - An audit reports only advisories reachable through `cairn why`.
- **Cost:** Phase 8 work. Touches 0008 and 0045 item 8.
- **When:** Phase 8.
- **Verdict:** adopt later, medium confidence.

## Looked at and declined
- **`node:vm` for isolating extern code:** the docs say it "is not a security mechanism" (opened: https://nodejs.org/api/vm.html).
- **ShadowRealm:** Stage 2.7, not shipped (opened: https://github.com/tc39/proposal-shadowrealm). Revisit when it ships.
- **`eval`, `Function`, `setTimeout(string)`:** the loader uses none. The CSP test (item 11) keeps it that way.
- **`==` coercion:** Cairn's equality is typed and the loader uses `===`. Nothing to add.
- **TypeScript's `any`, casts, bivariance and index signatures:** every crossing is checked when the program runs (item 2), so `.d.ts` lies can't reach Cairn. The planned `.d.ts`-versus-`extern` checker should stay advisory. Already covered by B-N1.
- **`structuredClone` and `postMessage`:** nothing crosses to a worker before `Spawn`. When it does, require the same checked copy.
- **A faster non-cryptographic `Random`:** 0048 is already right.
- **A sandbox from Node's permission model:** declined as a guarantee. It is kept only as a seat belt (item 9).

## Where this history says Cairn's design is wrong today
1. The loader trusts inherited options. Reproduced; item 1.
2. `instantiate()` hands out raw exports, which bypass 0049's check on the way in. Reproduced; item 2.
3. 0049's "`Bytes` shared, not copied", together with its "the same mapping, the other way, is what an `extern` uses", would give npm code the whole of linear memory. Reproduced; item 4.
4. `double.Parse` has quadratic regex backtracking. Reproduced; item 6.
5. Three CI jobs run npm install scripts (read from the workflows); item 10.
6. **Wording.** 0048's "a host that hands a module over vouches for what its bindings claim" is how the system is built, but npm's history (event-stream, colors in Jan 2022 from memory, node-ipc CVE-2022-23812, whose NVD page I couldn't load) shows vouching by a project that doesn't read its transitive dependencies. Until items 9 and 14 exist, the site should not let the line suggest that `extern` code is confined.

**Two notes on the repository:**
- `module:` in `[Js(...)]` is still reserved: `cairn check ext.crn` gives C0111, as expected before M6.
- The workflows' actions are pinned by commit SHA, which is good after the tj-actions tag repointing (CVE-2025-30066, from memory).

## Summary

| Proposal | Verdict | Phase | Confidence |
|---|---|---|---|
| 1. Loader reads only own options; null-prototype imports | Adopt | Now, before M6 | High |
| 2. The crossing never coerces and reads once; no raw exports | Adopt | M6/M7, settle before M6 | High |
| 3. Own data properties only; `__proto__` fields refused | Adopt | M6 | High |
| 4. `Bytes` to an `extern` copied | Adopt | Before M6 | High |
| 5. Import namespaces are the grant; module hash in the loader | Adopt | M6 (hash M6/M7) | High / Medium |
| 6. Linear-time parsing; fix `parse_ok`; `[Pattern]` linear | Adopt | Now; Phase 6 for patterns | High |
| 7. Decoding limits, no panics on input; `long` from source text | Adopt | M6 | High |
| 8. `[modules]` pinned, aged, existence-checked (B-M10) | Adopt | M6/M7 | High |
| 9. `cairn run`/`test` under Node/Deno permissions | Adopt | M6 | Medium |
| 10. npm publish hygiene; `--ignore-scripts` in CI | Adopt | M7; CI now | High |
| 11. Strict CSP and Trusted Types test; no HTML string sink | Adopt | M6 | High |
| 12. Built-ins captured; works after `lockdown()` | Adopt | M6 | Medium |
| 13. Re-entry rule during `extern` calls | Adopt | M6 | Medium |
| 14. SES compartments for npm modules | Adopt later | Phase 8 | Low–Medium |
| 15. Lockfile matches manifest; reachability-filtered advisories | Adopt later | Phase 8 | Medium |
| `node:vm`, ShadowRealm as isolation | Decline | — | High |
