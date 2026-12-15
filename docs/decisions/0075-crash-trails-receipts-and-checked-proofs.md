# 0075: Crash trails, run receipts and proofs that are checked, never made

- Status: accepted (v0)
- Date: 2026-12-12

## Context

On 11 December 2026 the maintainer asked two questions while `Log` was being built. Should Cairn have breadcrumbs "like Angular, or any other framework or language that does it better", or its own equivalent? And do zero-knowledge proofs belong in Cairn in any capacity? Each went to an independent, read-only research agent. Their reports are kept as handed back, as research reports [K](../research/2026-12-11-breadcrumbs.md) and [L](../research/2026-12-11-zero-knowledge.md).

**Report K** found that "breadcrumbs" means two things:

- a navigation trail derived from a route tree (Angular's route `data`, React Router's `handle`, TanStack Router's typed `staticData`);
- the trail of recent events a crash reporter attaches to an error (Sentry, Bugsnag, .NET's log buffering, Go's flight recorder).

Cairn has neither. In a program that logs and then panics, the `DEBUG` record before the panic is never made, and nothing joins the `INFO` record to the panic's text. The report argues that the second meaning gives Cairn more, for three reasons:

- every effect already passes through the host;
- a log event's template is fixed when compiling;
- the agent loop is the standard library's.

So Cairn can keep a trail that holds no user data by construction, which the products it studied can't.

**Report L** answered "only a small piece, and later":

- Proving needs GPUs and gigabytes, and no host Cairn targets has a prover.
- For a Cairn program's own computation, deterministic replay (decision 0016) is the verifier, by running it again.
- What a program needs is to *check* proofs and signatures others make: a person's credential, and some day a model provider's evidence.
- Cairo, StarkWare's language built for zero-knowledge proofs, is one letter from Cairn and also "Rust-inspired". Putting ZK in Cairn's headline would invite confusion.

Both reports found side issues, each checked against the compiler and each held:

- a record field named after its own type (`record Line(Product Product, int Qty)`) hides that type's constructor inside the record's methods (C0207, no fix), where C# allows both;
- `Some(Home())` returned as a `Place?` checks but is C0301 when built;
- `uses Nothing` on an `extern` reports C0262 twice;
- the roadmap's Phase 4 card listed HMAC and HKDF among `Std.Crypto`'s keyless parts, which decision 0036 places in Phase 5.

## Decision

Chosen by the project's owner: the recommendation, which adopts nine proposals and defers three.

### Phase 4, milestone 6

1. **ECDSA P-256 verification in `Std.Crypto`** (L-2). `P256PublicKey`, imported from a JWK or a COSE key, beside Ed25519's `PublicKey`. Its `Verify` accepts a signature as raw `r || s` or as DER, since WebAuthn sends DER and Web Crypto wants raw.
   - **The algorithm comes from the key's type, never from the message.** No `alg` field in a token chooses how it is checked. This is decision 0036's "no algorithm names in strings", applied to verifying.
   - Passkeys, ISO mdoc, SD-JWT and the OpenID4VC high-assurance profile all sign with ES256, so this is what identity formats need.
   - ECDH-ES on P-256 needs a key, so it comes in Phase 5 with the other keyed parts.
2. **Rules for any proof verifier, from now on** (L-5). A verifier in a package, in `Std` or in the framework:
   - takes the statement with the proof, `Verify(verifyingKey, publicInputs, proof)`, the public inputs coming from the verifier's own values, never parsed out of what the prover sent;
   - has its verifying key pinned when compiling (`embed`, with its hash), never fetched or taken from the request;
   - names its proof system as a type, never a string;
   - answers with a `Result` and a reason, never part of an answer, and parses within decision 0068's limits;
   - states its security level and whether it survives a quantum computer, and is pinned by the lockfile.

   No prover, circuit compiler or trusted setup is ever part of Cairn's toolchain.
3. **Cairn says it is not StarkWare's Cairo** (L-7): once in the README's FAQ now, and in `llms.txt` when that is written. The model benchmark's failures are read for Cairo's words (`felt252`, `fn main`) to see whether models confuse the two. "Zero-knowledge" and "provable" stay out of the line and the home page, as decision 0032 says to claim only what runs.

### Phase 4, milestone 7

4. **A crash trail the host keeps** (K-1). The host keeps a ring of crumbs for each root (a request, a test, the entry file's statements, a call the host makes into the program). A task's crumbs join its root's, following chapter 4's owner tree.
   - **Every `Log` call leaves a crumb, written or not.** `log_on` already crosses to the host before any value is worked out, so a disabled level costs one write to the ring and still evaluates nothing. A written crumb carries its record's `seq`.
   - **Every capability call leaves a crumb, from its binding:** `Http`'s method, server, status and duration with `Std.Http`; `Db`'s and `Kv`'s statement kind, table, rows and duration, grants refused and budgets exceeded in Phase 5; `Llm`'s model, tokens and stop reason, and a tool's name, effect and outcome in Phase 6.
   - **A crumb holds only names and numbers the compiler or the configuration wrote:** a template, a function's or a case's name, a model's or a table's name. It never holds a value, a path, a query string, a prompt or a reply. So it carries no user data and needs no hook to scrub it, and every crumb a program can leave is known when it is built.
   - **A failure carries the ring as `cairn.crumbs`:** the panic's `FATAL` record, the canonical line of a request answered with a 5xx or cut off, the record of an `Err` that ends a program at its root, a failed test's report in `cairn test` and `cairn mcp`, and an agent's failed run. It is not on every `Log.Error`.
   - **The ring lives in the host**, never in the module, so it outlives a panicked instance, the program can't read it, `Log` still uses nothing and replay is unchanged. Rings are never shared between roots.
   - **Exported, each crumb is a log-based event** joined to its trace, not a span event, which OpenTelemetry is retiring.
   - **One setting:** `[log] crumbs = 50`, or `0` for none. No filter or hook is written in Cairn.

### Phase 4, `extern`'s fourth cut, or Phase 8

5. **A pure WebAssembly module, bound with no capability** (L-4). A `[modules]` entry may be a `.wasm` file pinned by its hash.
   - The loader refuses it unless it imports nothing, apart from a memory it brings, and instantiates it with no imports, so it can reach nothing.
   - An `extern` into it needs no `uses`, and replay need not record its results.
   - So a pure verifier, parser or compressor stops costing `Ffi`, the widest capability, as every binding does today (C0272).
   - `Bytes` cross by copy into and out of the module's own memory. If that isn't cheap in the fourth cut, it moves to Phase 8 with packages.

### Phase 5

6. **Error return traces begin at the call that failed** (K-4). The roadmap's error return traces, from Zig, gain three things:
   - the trail starts at the capability call that made the `Err`, marked by its crumb;
   - each `From` conversion at a `?` and each `MapErr` adds a step naming both types;
   - places and type names only, never values.

   Release builds still leave them out. The traces get their own record in Phase 5's design, which takes this in.
7. **Run receipts** (L-1). At the end of a run or of each request the host writes a receipt and signs it with an Ed25519 key it holds, as an in-toto statement in a DSSE envelope. The receipt holds:
   - the module's hash;
   - the grants and budgets;
   - the trace's hash;
   - the head of the audit stream (decision 0073);
   - for each model call: the provider, the model, keyed digests of the prompt and the reply, and the provider's evidence.

   A third party can check it without the host's secret, unlike decision 0068's sealed traces. Publishing the audit stream's checkpoints to a transparency log is the host's option. `cairn replay run.trace --verify run.receipt` comes in Phase 7: it checks the signature and the module's hash, replays the run, and confirms every output.
8. **A model's reply can carry the provider's evidence** (L-6). Phase 5's trace format reserves an `evidence` field on each model call, and Phase 6's reply type has `Evidence` (none, attested, proven). The host's adapter checks it, and a grant can require it (`evidence = "attested"`), once a provider offers evidence, after v0.1. Cairn only routes and records evidence. It never makes it.

### Phase 6

9. **`agent.Steps`** (K-2). An agent's or a chat's run keeps a `List<Step>`, bounded by `maxSteps`: one step per model call and per tool call, plus approvals, cleared results, compaction and budget events.
   - Every string in a step is a name; a step holds no prompt, reply, argument or result text.
   - The steps go into `cairn.crumbs` when the run fails, into `cairn mcp`'s `test` and eval output, and to `Manager.Approve` and `Extend`.
   - Exported, they take OpenTelemetry's GenAI names.
   - A step's number is its place in Phase 5's trace format, so with recording on it leads to the full content.

### Deferred

10. **Keeping only failed requests' recordings** (K-3, `[trace] keep = "failed"`): to Phase 5's design of the recorder. It has to choose between two things, since decision 0073 masks a `[Personal]` value in every trace and a masked value breaks exact replay: either kept traces hold personal data, encrypted at rest and kept for a limited time, or they replay only up to the first masked value.
11. **Navigation breadcrumbs from typed places** (K-5): to the framework (decision 0044), with Phase 10 for the browser. A place is a record whose parent is built from its own fields, and the framework derives the page title, the ARIA `nav`, `BreadcrumbList` JSON-LD escaped by a typed builder, and `cairn check --emit routes`. Until then, `Http.Serve`'s handlers leave room for it, and the name `Page` stays with `Page<T>`.
12. **Verified credentials, and zero-knowledge presentations behind them** (L-3): after v0.1, as a package, when the first Cairn service must accept a credential (the EU's age verification has required a zero-knowledge presentation since August 2026). SD-JWT VC and mdoc first, turned into an `opaque` proof-of-identity type by the application (decision 0067, item 7); a ZK verifier later, behind the same call, as a pure module (item 5). Item 1 is its first piece.

### Not taken

- **From report K:**
  - a breadcrumb API for programs (`Log.Debug` is the manual crumb, and costs nothing when off);
  - hooks written in Cairn that change or drop crumbs;
  - values, paths, query strings, prompt or tool text in crumbs, even as an option;
  - patching `fetch` or `console`, or naming clicks by an element's text;
  - a ring shared between requests;
  - always-on recording;
  - `.Context("...")` strings on `Result`;
  - crumbs as span events;
  - crumbs built from URL segments;
  - navigation crumbs before the framework.
- **From report L:**
  - a proving API in any form;
  - a generic `Zk.Verify(Bytes, Bytes)` in the standard library now;
  - Cairn, or a subset of it, as a circuit language;
  - a zkVM or zkWasm backend that proves Cairn runs (no zkVM proves WebAssembly GC, and replay already verifies them);
  - zkML in the language or `Std`;
  - BBS+ signatures now;
  - pairing or field arithmetic written in Cairn;
  - any trusted setup or ceremony run by the project;
  - blockchain features;
  - "zero-knowledge" or "provable" in the positioning.

## Why

- **The host already sees everything a crash trail needs.** Every `Log` call crosses to it before its values exist, and every effect goes through a binding. A trail of names and numbers is safe to keep and send by construction, which Sentry's and Datadog's automatic trails are not: they carry query strings and an element's text. It serves both halves of the line: an operator sees what led to a crash without raising levels or recording traffic, and a coding agent sees a failing test's trail in `cairn mcp`, with nothing for a model to remember to write.
- **An agent's steps are the trail that matters most in AI software.** Today `Agent.Run` says that a run stopped, not what it did. A typed list with no content can go wherever logs go, unlike the defaults of the OpenAI Agents SDK and Sentry's agent monitoring, which collect prompts and replies.
- **For Cairn, checking is the right half of zero-knowledge.** Verification is cheap, deterministic and needs no secret. Proving is none of those, and it would add Cairn's compiler to what has to be trusted. The verifiable story AI software wants (this code, these inputs, these outputs) comes from signatures and replay, which Cairn already plans. ZK earns a place only at the edges: a person proving something about themselves, and a provider proving its inference. Both are verification.
- **P-256 is the piece identity can't do without.** Passkeys and digital credentials sign with it. Web Crypto has it on every host, so it costs no new dependency.
- **The pure module answers a gap ZK exposed but didn't cause.** Any pure library bound today costs `Ffi`.

## Consequences

- `docs/research/README.md`: K-1, K-2, K-4 and L-1, L-2, L-4 to L-7 are adopted with their phases; K-3, K-5 and L-3 are deferred to the phases named above.
- `spec/07-runtime.md`: the Logs section says what the crash trail is (milestone 7), and the Cryptography section adds P-256 verification and the rules for verifiers.
- `docs/stdlib.md`: `P256PublicKey.ImportJwk`, `ImportCose` and `Verify` in milestone 6; `agent.Steps` in Phase 6.
- `README.md`'s FAQ says Cairn is not StarkWare's Cairo.
- The roadmap: the crash trail in milestone 7; the pure module with `extern`'s fourth cut; receipts, error traces from the failing call and the reserved evidence field in Phase 5; `agent.Steps` in Phase 6; credentials after v0.1. The Phase 4 card's list of `Std.Crypto`'s keyless parts is corrected to hashing, comparing, verifying a signature and random bytes.
- The three side findings are fixed in the next batch of milestone 6, each with a corpus program.

## Open

- How many crumbs by default, and their exact size, are set when built and measured by decision 0064's server benchmark. 50 crumbs are about 5 to 8 KB of JSON.
- Phase 5 chooses K-3's privacy rule.
- The ABI for `Bytes` crossing into a pure module, until the component model gives one.
- No standard format exists yet in which model providers return evidence.
