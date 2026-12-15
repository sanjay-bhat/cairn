# Research L: zero-knowledge proofs

- Date: 2026-12-11
- By: an independent research agent, read-only, asked by the maintainer
- Asked: zero-knowledge proofs seem novel: can we research them and add them to Cairn in any capacity?
- Status of each proposal: [README.md](README.md)

This is the agent's report as it was handed back, unedited. It is a model's output: its sources were found by the agent and are marked by it as read, seen in search results, from memory, or its own estimate or judgement. One of its findings was checked against the compiler the day it came back, and held: `uses Nothing` on an `extern` gives C0262 twice for the same place, with no fix.

---

# Research L: zero-knowledge proofs

- Date: 2026-12-11
- By: an independent research agent, read-only, asked by the maintainer
- Asked: Zero-knowledge proofs seem novel. Can we research them and add them to Cairn in any capacity?

## What I read in the repository

I read these in full:
- `AGENTS.md`: rules and workflow.
- The spec's README.
- Chapter 3: permissions.
- Chapter 7: hosts, hashing, cryptography, JavaScript interop and size.
- `docs/stdlib.md`: the namespaces and Std.Crypto's names.
- Decisions 0001, 0007, 0032, 0036, 0044, 0045, 0067, 0068, 0071, 0073 and 0074.
- `docs/research/README.md`.
- The Lean report (`docs/research/2026-12-08-lean.md`), which set this report's shape.
- `docs/phase-4.md`.
- The roadmap's cards for Phases 4 to 8 and after v0.1, read as text with the HTML removed.

I read parts of these:
- Decision 0016: items 1 to 4.
- Decision 0069: the `extern` syntax.
- The PHP report, item 7: proof of identity as an opaque value.
- The logging report, item 12: the hash-chained audit stream.
- The Python report, item 1: sealed traces.
- The scope section of `docs/audits/README.md`.

I searched `docs/`, `spec/`, `AGENTS.md`, `README.md`, `brand/` and `site/` for these words: Cairo, zero-knowledge, ZK, SNARK, STARK, attestation, enclave, Sigstore, Rekor, transparency log, SD-JWT, passkey, WebAuthn and BBS.
- None of them appear, apart from "provenance", which is used in the sense of decision 0045's host tags.
- Nothing in the repository mentions StarkWare's Cairo.

I changed nothing in the repository. I wrote eight probe files and one JavaScript stand-in, all in the scratch folder I was given (`research-l/`), and ran them with `target/debug/cairn` (0.0.0). The last section lists them.

### What Cairn has on cryptography today

- **Nothing in `Std.Crypto` is built.** `using Std.Crypto;` is accepted without a check, and `Crypto.Sha256(...)` gives `C0202 unknown name 'Crypto'` (probe 1). The design is decision 0036: everything goes through the platform's Web Crypto, keys are opaque handles, there is no nonce parameter, and there are no algorithm names in strings.
  - **Milestone 6:** SHA-256 and SHA-512, `Crypto.Equal`, Ed25519 `PublicKey.Verify`, and `RandomBytes`.
  - **Phase 5:** AES-256-GCM, HMAC, HKDF, Ed25519 signing, HPKE over X25519, and PBKDF2.
  - **After v0.1:** Argon2id, as a separately compiled module (0036's option C, kept for that one job), and hybrid X25519 with ML-KEM-768.
- **Built, but not cryptography:**
  - Seeded SipHash-1-3 for map keys (chapter 7, "Hashing").
  - `opaque` types (milestone 2). They already give "proof of identity as a type" its shape (probe 7).
- **Integrity already planned:**
  - Traces sealed by a MAC under a key the host holds (0068, item 13 / F1; Phase 5).
  - An audit stream only the host writes, hash-chained (0073, item 13; Phase 5). Its report says the chain is MACed when the host holds a key.
  - Prompts embedded with their hash (Phase 6).
  - Lockfile content hashes, and a Go-style public append-only log of package hashes (Phase 8).
  - Release checksums and attestation, which are in the audit's scope.
- **Not planned anywhere:** pairing curves, ECDSA P-256, and anything zero-knowledge.
- **A small inconsistency:**
  - The roadmap's Phase 4 card lists Std.Crypto's "parts that hold no key" as "hashing, HMAC, HKDF and verifying a signature".
  - HMAC and HKDF both take a key, and decision 0036 and `docs/stdlib.md` both place them in Phase 5.

## Source key

- **[read]**: I opened the page and read it. For one PDF I couldn't open, I say so.
- **[search]**: seen only in search-result summaries.
- **[memory]**: from my own knowledge, not checked in this session.
- **[estimate]** and **[judgement]**: my own numbers or reasoning. Nothing was measured.

## ZK in one page

**The idea.** A *prover* convinces a *verifier* that a statement is true: "I know a value *w* such that the check *C(x, w)* passes."
- *x* is the **public input**, which the verifier sees. *w* is the **witness**, which stays private.
- A proof system promises three things:
  - **completeness:** honest proofs verify;
  - **soundness:** false statements don't;
  - **zero knowledge:** the verifier learns nothing beyond the fact that the statement is true.
- **Succinct** means the proof is small and checking it is much cheaper than running *C*.
- Most "ZK" in production is used for succinctness, not secrecy: rollups prove that a batch of transactions was executed correctly, and hide nothing ("validity proofs") [memory].

**How a statement becomes provable.** *C* is written as a set of polynomial constraints over a prime field: R1CS for Groth16, PLONK-style gates and lookups for PLONK and Halo2, and AIR for STARKs [memory].
- Every value is a number modulo a large prime *p*. There are no machine integers and no overflow (it wraps silently).
- A branch costs both of its sides, a loop needs a fixed upper bound, and there is no heap.
- The witness is computed by ordinary code, and the constraints check it. Any gap between "what the code computed" and "what the constraints check" is an **under-constrained circuit**: the verifier accepts proofs of false statements.

**Making it one message.** The verifier's random challenges are replaced by hashes of the transcript (Fiat–Shamir). The hash must cover the whole statement. Leaving out the public inputs is the "Frozen Heart" bug class ([Trail of Bits](https://blog.trailofbits.com/2022/04/18/the-frozen-heart-vulnerability-in-plonk/) [read]).

**The families:**

| Family | Examples | Setup | Proof size | Verify | Post-quantum | Status |
|---|---|---|---|---|---|---|
| Pairing SNARK, one setup per circuit | Groth16 | trusted, per circuit | ~128–256 bytes, depending on encoding [search] | ~1.5 ms in one benchmark [search] | no | production for years (Zcash, Ethereum apps) [memory] |
| Pairing SNARK, universal setup | PLONK with KZG commitments; Aztec's UltraHonk | one shared ceremony; Ethereum's KZG ceremony had over 140,000 contributors [search] | around a kilobyte [memory] | milliseconds [memory] | no | production [memory] |
| Discrete log, transparent | Halo2 with IPA (Zcash Orchard), Bulletproofs | none | kilobytes | slower [memory] | no | production [memory] |
| Hash-based, transparent | STARKs (FRI; StarkWare's Circle-STARK prover S-two), Ligero with sumcheck (Google's Longfellow), WHIR | none | tens to hundreds of KB: a Circle STARK of 84 KB in one benchmark [search]; Ethereum's target is at most 300 KiB [read] | milliseconds | believed so (hashes only) [memory] | production: S-two proves every Starknet block from January 2026 [search] |
| Folding and IVC | Nova, HyperNova, ProtoGalaxy; lattice-based LatticeFold | varies | n/a | n/a | the lattice variants aim at it | research: the Sonobe library calls itself experimental and unaudited [search] |

**Costs and maturity in 2025–2026:**
- **Proving is orders of magnitude slower than running the program**, and much of the field's money goes into GPUs:
  - The Ethereum Foundation's working definition of "real-time" is 99% of blocks proved within 10 s, on at most $100k of hardware and 10 kW ([EF, July 2025](https://blog.ethereum.org/2025/07/10/realtime-proving) [read]).
  - Succinct's SP1 Hypercube proved 99.7% of 954 sampled blocks in under 12 s on 16 RTX 5090s ([Nov 2025](https://blog.succinct.xyz/real-time-proving-16-gpus/) [read]).
  - RISC Zero's market quotes a median under $0.04 per billion cycles, a vendor figure ([Boundless](https://boundless.network/blog/real-economics-of-proving) [search]).
- **Security parameters are still moving.**
  - In December 2025 the Ethereum Foundation declared "The performance sprint is over". Its targets are 100-bit *provable* security by May 2026 and 128-bit by the end of 2026, with proofs of at most 600 and then 300 KiB.
  - Some conjectures behind STARK parameters have been disproven, so a system advertised at 100 bits "might really offer 80" ([EF](https://blog.ethereum.org/2025/12/18/zkevm-security-foundations) [read]).
  - BN254, the curve under most Ethereum SNARKs, gives about 100 bits, not the 128 once assumed ([IETF draft](https://datatracker.ietf.org/doc/html/draft-irtf-cfrg-pairing-friendly-curves) [search]).
- **Post-quantum:** pairing and discrete-log systems (Groth16, KZG-PLONK, Halo2-IPA, BBS signatures) fall to a large quantum computer. Hash-based systems are believed to survive [memory]. Longfellow is listed as post-quantum and Crescent, Microsoft's Groth16-based rival, as not ([comparison](https://eid-privacy.github.io/wp0/2025/11/28/crescent-longfellow-showdown.html) [read]).
- **What is production today:**
  - blockchains;
  - identity: Google's Longfellow, open-sourced 3 July 2025 for age assurance ([Google](https://blog.google/technology/safety-security/opening-up-zero-knowledge-proof-technology-to-promote-privacy-in-age-assurance/) [read]; [repo](https://github.com/google/longfellow-zk) [read]).
- **Early production:** zkVMs sold as services.
- **Research:** zkML for large models, folding, lattice schemes, and proving a managed-language runtime.

### ZK languages and VMs

| Language or VM | Model | What stands out |
|---|---|---|
| **Circom** (iden3) | templates of signals; Groth16 or PLONK through snarkjs | `<==` assigns *and* constrains; `<--` only assigns, and the compiler doesn't flag it. The Circomspect analyser warns on every `<--` ([Trail of Bits](https://blog.trailofbits.com/2022/09/15/it-pays-to-be-circomspect/) [search]) |
| **Noir** (Aztec) | Rust-like; compiles to ACIR; backend-agnostic | An `unconstrained fn` can only be called inside `unsafe { }`. A `// Safety:` comment is expected, with a warning otherwise. A default compiler pass reports a bug when a result of unconstrained code never reaches a constraint ([docs](https://noir-lang.org/docs/noir/concepts/unconstrained) [read]) |
| **Leo** (Aleo) | Rust-inspired; compiles to Aleo instructions for snarkVM | Records model private state [search] |
| **Cairo** (StarkWare) | "The Rust-inspired language that makes it easy to build scalable dApps with the power of validity proofs" ([cairo-lang.org](https://www.cairo-lang.org/) [read]) | Cairo → Sierra → CASM. Sierra is designed so that every run, even a failing one, can be proved [search]. Proved by S-two [search] |
| **o1js** (Mina) | a TypeScript library; circuits are TypeScript code over provable types | Shows the "library, not a language" route [search] |
| **Lurk** | a Lisp proved through one universal circuit | Current status unclear [search] |
| **RISC Zero, SP1, Jolt** | zkVMs: ordinary Rust compiled to RISC-V, and the execution trace proved | Hashes and curves run as "precompiles". Jolt is built on lookups and sumcheck [search] |
| **zkWasm** (Delphinus) | a WebAssembly VM inside circuits | Supports "almost all Wasm except floating-point operations" [search]. A CCS 2026 Coq proof of its circuits found critical bugs, among them a missing constraint on `Return` [search]. I found **nothing** on Wasm GC support in any zkVM [search] |

**What a language designer learns:**
1. **Field arithmetic is the opposite of Cairn's arithmetic.** It wraps silently modulo *p*, and a comparison needs a range-check gadget. Cairn traps on overflow (probe 3), which is right for application code and wrong for circuits.
2. **Constraint-friendly types are bounded.** Range-checked `u8` and `u32`, fixed-size arrays, nothing on a heap. A string or list costs as much as its largest possible size.
3. **Witness versus public input is part of the type.** Exposing a private input is the privacy bug; forgetting to bind a public input is the soundness bug. Cairn's `Secret<T>` marks what must not leave; a circuit language must instead mark what the verifier *does* see.
4. **The unconstrained step must look different from the constrained one**, and the compiler must check that it was later constrained. Noir does all three: `unsafe`, `// Safety:`, and the check that every unconstrained result reaches a constraint. Circom learned it late, through an outside tool.
5. **"Compute, then constrain" is exactly how to treat a model's reply.** A model is an unconstrained oracle; its output is a witness that must pass checks before it is trusted.
   - Cairn already adopted this: quarantined extraction (0045, item 2), decoding through a type's own `Parse` (0067, item 12), and record invariants (0074, item 8).
   - ZK languages are independent evidence for those decisions, not a reason for a new feature.

### The name: Cairo and Cairn

- **The two names differ by one letter, and the languages look alike.** Both are pitched with Rust (Cairo is "Rust-inspired"; Cairn has "Rust-style types"), and both compile for a virtual machine. Cairo is the best-known language built *for* ZK [read].
- **Models may drift toward it.** Cairo has years of public code and documentation; a model asked for Cairn code may drift into Cairo's syntax, writing `fn` and `felt252` [judgement]. Cairo's file extension is `.cairo` [memory], against Cairn's `.crn`.
- **Adding ZK features would make the confusion worse.** If Cairn adds and markets them, "Cairn ZK" reads as a typo for "Cairo ZK", and articles comparing ZK languages will mix the two up. This is a marketing reason, beside the technical ones below, to keep ZK out of the headline.
- **I didn't check how search results look today.** The privacy rule kept me from searching the project's own name, so the maintainer should check that by hand. Proposal 7 is the cheap answer.

## Verdict on "in what capacity"

**ZK belongs in Cairn only as something a program *checks*: never something it *proves*, and never a language Cairn compiles to.**

For AI software, most of what people want from "verifiable AI" comes cheaper from signatures, transparency logs, attestation, and something Cairn already has: deterministic replay.

**Why replay beats ZK for Cairn's own code.** A ZK proof replaces re-execution when one of two things holds:
- the verifier mustn't see the inputs (privacy);
- re-running is too expensive (succinctness).

In a Cairn AI service, neither holds for the Cairn code:
- The expensive step is the model call. It is a host call, so a proof of the Cairn program would take its reply as an unproven input.
- The Cairn code itself is cheap, and anyone with the trace and the code hash can re-run it and compare (decision 0016).

So for Cairn's own computation, **re-execution from a signed trace is the verifier** (proposal 1). ZK earns a place only at the two edges:
- a *person* proving something about themselves without revealing it (credentials, proposals 2 and 3);
- a *model provider* proving its inference (proposal 6).

Both are verification. Neither needs a prover, a circuit or a trusted setup in Cairn.

**The size of it.** That makes seven proposals, about three to five person-weeks from Phase 4 to after v0.1, and most of them aren't ZK at all. Only two things touch Phase 4: ECDSA P-256 verification (proposal 2) and the rules for verifiers, written down (proposal 5). The one truly zero-knowledge piece, accepting a ZK age proof, waits until a Cairn service has to accept the EU's age proof, which is after v0.1.

## Ranked proposals, strongest first

### 1. Run receipts: a signed, chained record that replay can check

**What it is.**
- At the end of a run, or of each request, the host writes a receipt:
  - the module's hash;
  - the grants and budgets;
  - the hash of the trace;
  - the head of the audit chain (0073, item 13);
  - for each model call: the provider, the model, hashes of the prompt and reply, and the provider's evidence if any (proposal 6).
- The host signs the receipt with an Ed25519 key it holds, whose public half it publishes.
- It is written as an in-toto statement in a DSSE envelope [memory], so existing tooling can read it. Sigstore's Rekor v2 (general availability October 2025) accepts `dsse` and `hashedrekord` entries and returns an inclusion proof to keep beside the artifact ([Sigstore](https://blog.sigstore.dev/rekor-v2-ge/) [read]).
- Optionally, the host publishes the audit chain's checkpoints to a transparency log, so that it can't rewrite its own history later.
- `cairn replay run.trace --verify run.receipt` checks the signature, rebuilds or loads the module, checks its hash, replays the run and confirms that every output matches.

**What is new.** Decision 0068's sealed traces and decision 0073's chain use a *MAC*, so only the host can check them. A signature lets a *third party* check without the host's secret: a customer, an auditor, a regulator, or a model provider settling a dispute.

**How it reads** (none of this exists):

```text
$ cairn run --grant Llm,Net --receipt run.receipt app.crn        # Phase 5
$ cairn replay run.trace --verify run.receipt                    # Phase 7
receipt signed by host key ed25519:4f1c…        ok
module sha256:9b2e…                              matches app.crn as built
14 capability calls, 3 of them Llm (evidence: none)
replayed: every output equal
```

```json
{"_type": "https://in-toto.io/Statement/v1",
 "subject": [{"name": "app.wasm", "digest": {"sha256": "9b2e…"}}],
 "predicateType": "cairn.run/v0",
 "predicate": {"grants": ["Llm", "Net"], "trace": {"sha256": "c71d…"},
               "auditHead": "e02a…", "calls": 14,
               "models": [{"provider": "anthropic", "model": "…", "prompt": "hmac:…", "reply": "hmac:…", "evidence": null}]}}
```

**What it proves, and what it doesn't.**
- It proves that the host vouches for these inputs, this code and these outputs, and replay shows that the outputs follow from the inputs.
- It doesn't prove that the model reply came from the provider (that is proposal 6), or that the host itself was honest. The latter needs the host's own hardware attestation, after v0.1.

**Phase:** the format in Phase 5, with the trace format (0045, item 9; 0068, F1); `--verify` in Phase 7, with durable runs and shadow replay.

**Cost:**
- **Size:** zero bytes in programs. The signing code is a file beside the loader, imported only when a receipt is asked for, as decision 0073 does for exporters: about 2–4 KB of JavaScript [estimate]. It uses Web Crypto's Ed25519 and SHA-256, which decision 0036 already relies on.
- **Time:** about a week on top of the trace format [estimate].

**Risks:**
- A plain hash of a short prompt can be reversed by trying candidates, so prompt and reply digests are keyed (HMAC), and `[Personal]` policy applies to them (0073, item 10).
- The host's signing key needs rotation.
- `Ffi` results replay only when they are plain data (0016).

**What it touches:** the trace format, the loader, `cairn replay`, and the audit stream.

**The line:** "your product can safely run", and *shown* to have run as claimed. **AI-first:** an agent investigating a complaint gets one file to replay.

### 2. ECDSA P-256 verification in `Std.Crypto`, the algorithm chosen by the key's type

**What it is.** Every identity format an AI product will meet signs with ES256 (ECDSA over P-256 with SHA-256):
- WebAuthn and passkeys [memory];
- ISO mdoc's COSE signatures [memory];
- SD-JWT credentials;
- the OpenID4VC High Assurance Interoperability Profile, final in December 2025. Its issuers, verifiers and wallets "MUST support" ES256 and SHA-256, and encrypted responses use ECDH-ES on P-256 with AES-GCM ([HAIP](https://openid.net/specs/openid4vc-high-assurance-interoperability-profile-1_0-final.html) [read]).

Decision 0036 plans Ed25519 verification only. ECDSA P-256 is in Web Crypto on every host [memory], so this is option A of decision 0036: no new dependency and no keyed code in Cairn.

**The rule that matters:** the algorithm comes from the *type of the key*, never from a field in the message.
- JOSE's `alg` header is the classic way to confuse a verifier into a weaker check (`alg: none`, or HS256 against an RSA key) [memory].
- This is decision 0036's "no algorithm names in strings", applied to verifying. The default for verifying is whatever the *signer* chose, and the caller states it by importing a key of that type.

```cairn
using Std.Crypto;

// Planned for milestone 6: PublicKey.Verify, Ed25519 only.
// New (does not exist): P256PublicKey, imported from a JWK or COSE key, whose Verify
// accepts both raw r||s and DER signatures (WebAuthn sends DER, Web Crypto wants raw).
async Result<bool, CryptoError> IssuerSigned(Bytes issuerJwk, Bytes signedPart, Bytes signature) {
    let key = await P256PublicKey.ImportJwk(issuerJwk)?;
    return Ok(await key.Verify(signedPart, signature));
}
```

**Phase:** verification in milestone 6, beside Ed25519 (no secret key, so decision 0036 allows it in Phase 4). ECDH-ES P-256 *decryption* needs a key, so it comes in Phase 5.

**Cost:** a few hundred bytes of glue, decision 0036's own figure for each function, and only in programs that call it. Days of work.

**Risks:**
- Encoding bugs between DER and raw signatures, which the library must own and test.
- P-256 isn't post-quantum, the same as Ed25519; decision 0036's opaque key types let that change later.

**What it touches:** `Std.Crypto`, `docs/stdlib.md`, and a sentence amending decision 0036.

**The line:** "safely run". It is also the piece that makes passkeys and credentials (proposal 3) possible in a Cairn service.

### 3. Verified credentials as proof-of-identity types; ZK presentations later, behind the same call

**Why now matters.**
- **Age assurance is arriving for AI products specifically.**
  - Colorado and Georgia put a duty on companion-chatbot providers to estimate a user's age ([Tech Policy Press, Sept 2026](https://techpolicy.press/what-12-state-companion-bot-laws-demand-of-ai-providers) [read]).
  - California's SB 243 took effect on 1 January 2026, and New York passed a similar law [search].
- **The EU's age-verification solution made a zero-knowledge proof "the mandatory presentation mechanism" in August 2026**, with plain mdoc as the fallback, and is being piloted in seven countries ([ageverification.dev](https://ageverification.dev/) [read]).
  - Its Annex B names ECDSA anonymous credentials (Frigo and shelat, built on Ligero, i.e. Longfellow) "as an experimental feature" and says the scheme "has not been peer-reviewed" ([Annex B](https://ageverification.dev/Technical%20Specification/annexes/annex-B/annex-B-zkp/) [read]).
  - Google's later IETF slides list three security reviews and a second, bit-compatible implementation by ISRG [search]. The sources disagree, and the annex may simply be older.
- **The browser half has shipped.**
  - Chrome 141 (3 October 2025) and Safari 26 have the Digital Credentials API.
  - Chrome's example asks for `age_equal_or_over: 18` and cites Longfellow ZK ([Chrome](https://developer.chrome.com/blog/digital-credentials-api-shipped) [read]).
  - It is called from the page (`navigator.credentials.get`), and the response goes to the server to be verified.
- **SD-JWT is RFC 9901** (November 2025) [read].
  - It hides each claim behind a salted digest.
  - It is not unlinkable across verifiers unless the issuer hands out batches of credentials.
  - Unlinkability between issuer and verifier "cannot be achieved" by SD-JWT alone ([RFC 9901 §10.1](https://www.rfc-editor.org/rfc/rfc9901.html) [read]).
- **That gap is where ZK earns its place.** Longfellow proves that the issuer's ECDSA signature holds without showing the signature: about 1.17 s to prove and 0.68 s to verify on a Pixel 6 Pro, with no trusted setup and hashes only, against Crescent's 500 MB–1.1 GB of trusted parameters per circuit ([comparison](https://eid-privacy.github.io/wp0/2025/11/28/crescent-longfellow-showdown.html) [read]).

**What it is for Cairn.**
- Decision 0067, item 7, already says the framework takes "proof of identity as an opaque value". This gives that value a real source.
- **A package**, not the standard library, because the formats still move. Its `Presentation.Verify` checks an SD-JWT VC or an mdoc presentation:
  - the issuer's signature (proposal 2);
  - the digests and the key binding;
  - the nonce and audience;
  - expiry and the status list.
- **The application's own file turns the claims into an `opaque` type** that a handler requires.
- **Passkeys fit beside it:** a passkey says *which account* (possession of a key), and a credential says *what is true of the person*. A handler can require both, as two opaque values.
- **ZK presentations come later as a third format behind the same `Verify`.** Longfellow's verifier would run as a pure WebAssembly module (proposal 4), never as a function of `Std`.

This shape works today. Probe 7 checks, with one warning for the `todo()` that stands for the verifier, and both of its tests pass:

```cairn
record Claims(string Issuer, bool AgeOver18, string Audience);
enum CredentialError { Rejected, Expired, Revoked, WrongAudience, Refused }

/// Proof that the person behind this request is at least 18. Only this file can make one.
public opaque record Adult(string Audience) {
    public static Result<Adult, CredentialError> From(Claims c, string audience) {
        if (c.Audience != audience) {
            return Err(CredentialError.WrongAudience);
        }
        return if (c.AgeOver18) Ok(Adult(audience)) else Err(CredentialError.Refused);
    }
}

// Does not exist: the package's verifier (SD-JWT VC or mdoc; later a ZK proof), async, with
// `uses Net` for the issuer's status list.
// async Result<Claims, CredentialError> Presentation.Verify(Bytes response, Nonce nonce, Issuers trusted) uses Net

/// The route can't be reached without the proof: who may call is a type.
string Chat(Adult who, string message) => $"({who.Audience}) {message}";
```

**Phase:**
- The `Std` pieces in Phases 4 and 5 (proposal 2).
- The package and the framework's use of it after v0.1 (decision 0044).
- The ZK format when the first Cairn service must accept the EU's age proof, after v0.1.

**Cost:**
- **The package:** roughly 10–30 KB of Wasm in programs that use it (CBOR and COSE for mdoc, SD-JWT parsing, status lists) [estimate]. A few weeks.
- **The ZK verifier:** Longfellow is C++ with Android and iOS builds and no WebAssembly build listed [read]. Its size compiled to Wasm is unmeasured, probably hundreds of KB [estimate]. It sits outside every budget in decision 0007 and is loaded only by services that accept ZK proofs, as decision 0036 treats Argon2id.

**Risks:**
- The formats still churn (the ARF, HAIP).
- Trust lists: which issuers to accept.
- Revocation needs `Net`.
- The browser half needs `Std.Dom` and a binding.
- Claims are personal data, so `[Personal]` must cover them (0073, item 10).

**What it touches:** the framework, `Std.Crypto`, `Std.Dom`, and decision 0067's item 7.

**The line:** "safely run": an age-gated route can't be reached without the proof. **AI-first:** one call and one type, and a model can't forget the check, because the handler can't be called without the value.

### 4. A pure WebAssembly module, bound with no capability

**The gap (probe 4).**
- Today an `extern` must declare `Ffi` or a capability: C0272, "the compiler can't see into JavaScript, so a binding can't claim to use nothing".
- Every caller then needs `Ffi` (C0261 on each), and the run must grant it: without `--grant Ffi`, exit code 2.
- So binding a pure verifier makes `bool AgeOk(Bytes proof)` a function that `uses Ffi`, the widest capability, for a computation that touches nothing. The same is true of any pure library: a parser, a compressor, a verifier.
- `uses Nothing` isn't the answer: it is refused on an `extern` (probe 5).

**What it is.**
- A `[modules]` entry may be a `.wasm` file, pinned by hash (0068, item 10).
- The loader compiles it, **refuses it unless its list of imports (`WebAssembly.Module.imports`) is empty**, apart from a memory it brings, and instantiates it with an empty import object. Such a module can reach nothing, provably.
- An `extern` into it then needs no `uses`, and replay need not record its results. It is deterministic, except for the bit patterns of NaNs and running out of memory [memory].
- Rust verifiers already build this way: `sp1-verifier` supports `wasm32-unknown-unknown` with `no_std` and its default features turned off ([docs.rs](https://docs.rs/sp1-verifier) [search]).

```toml
# cairn.toml (does not exist in this form)
[modules]
"groth16" = { wasm = "./vendor/groth16_verify.wasm", sha256 = "…" }   # refused at load if it imports anything
```

```cairn
// Does not exist: [Wasm] binds an export of a module with no imports; no `uses` is needed.
[Wasm("verify", module: "groth16")]
extern bool VerifyGroth16(Bytes verifyingKey, Bytes publicInputs, Bytes proof);
```

**Phase:** designed with Phase 8's packages and compartments (0068, item 16), or with `extern`'s fourth cut if it proves cheap.

**Cost:**
- **Size:** about 1 KB of loader [estimate].
- **The ABI:** a convention for `Bytes` in and out (a pointer and a length into the module's own memory, copied as decision 0071 copies `Bytes`). The component model later gives a standard one (Wasmtime, after v0.1).
- **Time:** about a week.

**Risks:**
- A module with no imports can still loop or allocate up to its limit. It runs under the time budget, because Phase 5's step budget can't count instructions inside it.

**What it touches:** the loader, `[modules]`, `extern`, and replay.

**The line:** "safely run": no capability creep. **AI-first:** an agent adding a verifier or a parser doesn't have to widen the grants. This proposal is broader than ZK, and ZK is what exposed the gap.

### 5. Rules for any proof verifier, written down now

The security history below shows where verifiers break. Like decision 0036's rules, these five cost nothing today and bind any verifier later, whether in a package, in `Std` or in the framework:

1. **`Verify` takes the statement, not only the proof:** `Verify(verifyingKey, publicInputs, proof)`.
   - The public inputs come from the verifier's own values, never parsed out of the bundle the prover sent.
   - Frozen Heart was exploitable "only when the verifier accepts arbitrary public inputs from the prover" ([Trail of Bits](https://blog.trailofbits.com/2022/04/18/the-frozen-heart-vulnerability-in-plonk/) [read]).
2. **The verifying key is pinned when compiling**, with `embed("keys/age.vk")` and its hash (Phase 6's `embed`). It is never fetched at run time or taken from the request: a proof checked against the attacker's key proves nothing.
3. **The proof system is a type, not a string** (`Groth16Proof`, `LongfellowProof`), as decision 0036 has "no algorithm names in strings".
4. **The answer is a `Result` with a reason, never partial**, and parsing has decision 0068's limits (item 9). Proofs can be large: 19 MB in FlashProve ([Anthropic](https://www.anthropic.com/research/provable-inference) [read]).
5. **Each verifier states its security level and whether it is post-quantum**, for example "BN254: about 100 bits" [search], and the lockfile pins its version.

And one rule outside the five: **no prover, no circuit compiler and no trusted setup in Cairn's toolchain**.

**Phase:** now, as a paragraph in the decision that answers this report. **Cost:** none. **The line:** "safely run".

### 6. A model's reply can carry the provider's evidence, and a grant can require it

**Honest costs of verifiable inference today.**
- **zkLLM (CCS 2024):** a proof for a 13-billion-parameter model's whole inference in under 15 minutes, under 200 kB ([arXiv 2404.16109](https://arxiv.org/abs/2404.16109) [read]).
- **FlashProve (2 November 2026):**
  - proves Llama 4 Maverick at about 110 tokens a second on one H100, at a batch of 24, at 70–95 times the GPU time of serving the model with vLLM;
  - 19 MB of proof per 1,024 tokens, about 17 s to verify;
  - it covers an exact 4-bit integer version of the model under greedy decoding, not sampled output;
  - it is zero-knowledge about the weights, and an Apache-2.0 research prototype ([Anthropic](https://www.anthropic.com/research/provable-inference) [read]).
- **EZKL** suits small models. It pads circuits to 2^K rows, and one benchmark of single layers needed proving keys of 0.3–60 GB [search].
- **opML** is far cheaper, but its security is economic, not cryptographic, and it waits for a challenge period [search].
- **Trusted hardware is the cheap alternative today.** Confidential computing on NVIDIA Hopper GPUs costs "below 7%" for typical LLM queries ([arXiv 2409.03992](https://arxiv.org/abs/2409.03992v4) [read]), and attestation amortises to milliseconds per request [search].

**What it is.** The host's `Llm` adapter verifies whatever evidence the provider sends (a TEE attestation now, perhaps a proof later) before the program sees the reply.
- The reply carries `Evidence`: none, attested or proven.
- A grant can demand it, so a program handling sensitive data can't be routed to a provider that offers none.
- The receipt (proposal 1) records it.

```toml
# Does not exist: a grant that refuses replies without the provider's evidence.
[run.grant.Llm]
evidence = "attested"
```

```cairn
// Does not exist: Evidence on a reply, filled and checked by the host, never by the program.
if (reply.Evidence is Evidence.None) { Log.Warn($"unattested reply from {reply.Model}"); }
```

**Phase:**
- **Phase 5:** a reserved field in the trace format, which costs nothing now and would be a breaking change later.
- **Phase 6:** the field on the reply type.
- **After v0.1:** checking evidence, once a provider offers it.

**Cost:** fields only, for now.

**Risks:**
- I found no standard format in which model providers return evidence [judgement].
- Attestation proves the hardware and software stack, not that the answer is good.
- Checking attestation chains needs P-256 and P-384 and X.509 (proposal 2 is a start).

**The line:** "safely run". The evidence comes from the provider; Cairn only routes and records it.

### 7. Say "not Cairo", and keep ZK out of the headline

- **Say it once:** one sentence in the FAQ and in `llms.txt`: Cairn is not StarkWare's Cairo and doesn't prove programs.
- **Watch the benchmark:** the model benchmark's failure log is searched for Cairo's words (`felt252`, `fn main`), to see whether models confuse the two.
- **Leave the words out:** "zero-knowledge" and "provable" stay out of the line and the home page (decision 0032: never claim what doesn't run).

**Phase:** now. **Cost:** an hour.

## The six capacities, weighed

| Capacity | Verdict | Where it went |
|---|---|---|
| a. Verifying proofs in `Std.Crypto` | **Not in `Std` now.** There is no default proof format (decision 0036's rule of one default for each job), pairing curves aren't in Web Crypto on any host [search], and nobody needs one yet. Verifiers come in as pure Wasm modules in packages | Proposals 4 and 5 |
| b. Privacy-preserving identity | **Yes, with ZK last.** SD-JWT and mdoc need only Web Crypto primitives; ZK adds unlinkability once a service must accept it | Proposals 2 and 3 |
| c. Verifiable AI (zkML) | **Not in the language.** Providers prove, the host checks and records; trusted hardware is the cheap route today | Proposal 6 |
| d. Proving a Cairn program's run | **No.** Replay is the verifier | Proposal 1; "Advise against", item 4 |
| e. Cairn as a circuit language | **No** | "Advise against", item 3 |
| f. Non-ZK alternatives | **Yes, first.** They give most of the benefit at a fraction of the cost | Proposals 1 and 2 |

## Security history, and what a language prevents

- **Under-constrained circuits are most of the bugs.**
  - The USENIX Security 2024 study analysed "141 actual vulnerabilities in SNARK implementations" ([arXiv 2402.15293](https://arxiv.org/abs/2402.15293) [read]). 99 were in circuits, and 95 of those were under-constrained [search].
  - zkWasm's Coq proof found a missing constraint on `Return` that allowed forged returns [search].
  - A fuzzing study found 24 soundness bugs across seven zkVMs [search].
  - **What prevents it:** a separate, visible operator for the unchecked step, and a compiler check that its result is constrained later (Noir [read]); static analysis (Circomspect [search]); formal proofs.
- **Fiat–Shamir done wrong ("Frozen Heart", April 2022).**
  - snarkjs, gnark and Dusk's PLONK left the public inputs out of the challenge hash, which let a prover forge proofs. This was "not a vulnerability in the PlonK paper itself" [read].
  - The Bulletproofs paper itself recommended an insecure transform (CVE-2022-29566) [search].
  - **What prevents it:** the library builds the transcript from the whole statement and the caller never supplies one, as decision 0036's caller never supplies a nonce.
- **A flawed trusted setup: Zcash, 2018–2019.**
  - The BCTV14 setup produced extra parameters that allowed unlimited counterfeiting.
  - It was found in March 2018, fixed by the Sapling upgrade in October 2018, and disclosed in February 2019. No exploitation was found, but the team couldn't be certain there was none [search].
  - **What prevents it:** transparent systems, and no setup anywhere in Cairn.
- **Parameters that were weaker than claimed:** STARK conjectures disproven [read], and BN254 at about 100 bits [search].
- **The compiler is part of what is trusted.**
  - 48 of 88 known rustc and LLVM miscompilations make an SP1 guest commit a wrong output.
  - An LLM agent wrote plausible "optimisation" patches that trigger such a bug, for about $40 per project, and succeeded in 12 of 366 attempts ([arXiv 2611.04701](https://arxiv.org/abs/2611.04701) [read]).
  - If a Cairn program were ever proved, Cairn's own compiler would join the trusted base: one more reason to prove nothing.
- **Models write circuits badly.** Without help, o3 wrote correct Circom 20.29% of the time and correct Noir 28.38%; a tailored pipeline raised that to 87.85% and 97.79% ([arXiv 2509.11708](https://arxiv.org/abs/2509.11708v2) [read]). In a circuit, a wrong program often still produces a proof that verifies.
- **What carries over to Cairn without any ZK:**
  - a check that a type demands (opaque proof of identity) is Cairn's version of "every witness constrained";
  - decision 0074's ledger of escape hatches is Noir's `unsafe` and `// Safety:` as a report;
  - proposal 5's rules.

## What I advise against

1. **A proving API (`Zk.Prove`) in any form.** Proving needs gigabytes and GPUs. No host Cairn targets has a prover, and no program on an edge worker could run one.
2. **A generic `Crypto.Zk.Verify(bytes, bytes)` in the standard library now.**
   - There is no single proof format: each is tied to a curve, a system and a verifying key.
   - Pairing curves aren't in Web Crypto, so it would be decision 0036's option C (a compiled library) in `Std`, with nobody asking for it yet. Proposal 4 gives the same power without that cost.
3. **Cairn, or a subset of it, as a circuit language.**
   - Field semantics contradict checked integers.
   - Circuits have no GC heap, strings, unbounded loops or capabilities.
   - A subset with the same syntax and different meaning breaks "one way to do things".
   - Models write circuits badly, and their mistakes are silent [read].
   - Noir, Cairo and Leo already exist.
   - A constraint compiler and backend inside the 3 MB compiler budget (decision 0007) is unrealistic [judgement].
   - The name collision makes all of this worse.
4. **A zkVM or zkWasm backend that proves Cairn runs.**
   - I found no zkVM that proves Wasm GC [search]. zkWasm has no floating point [search].
   - The other route is a RISC-V zkVM running a Wasm GC engine's interpreter. Wasmtime has full Wasm GC from version 27, on by default from 47 [search]. That route multiplies an interpreter's overhead by proving's [judgement].
   - It would prove only the pure part, since `Llm` and `Net` replies enter as inputs nobody proved.
   - Replay already gives verification by re-execution, at no cost.
5. **zkML in the language or `Std`.** Even the best prototype costs 70–95 times the GPU time [read], and only the provider can run it. It belongs to providers and the host's adapter (proposal 6).
6. **BBS+ signatures now.**
   - BBS is still a CFRG draft (revision 14, October 2026) [search], and the W3C BBS cryptosuite is a 2024 Candidate Recommendation snapshot, as far as I found [search].
   - It isn't in Web Crypto, it is pairing-based and not post-quantum, and secure elements expose ECDSA, not BBS [search].
   - Revisit it if HAIP or the EU's architecture names it.
7. **Pairing or field arithmetic written in Cairn.**
   - Verification has no secret, so timing doesn't matter. But Cairn traps on 64-bit overflow (probe 3), so it would need limb arithmetic by hand.
   - Audited code already exists: noble-curves has four audits, the latest by Trail of Bits in August 2026, and covers BN254 and BLS12-381 [read]; arkworks covers the same in Rust.
8. **Any trusted setup or ceremony run by the project.**
9. **Blockchain features**: on-chain verifiers, wallets, tokens. They are outside decision 0001's focus.
10. **"Zero-knowledge" or "provable" anywhere in the positioning.** Decision 0032 says never to claim what doesn't run, and Cairo is one letter away.

## Already covered

- **Integrity and transparency:**
  - a hash-chained audit stream only the host writes (0073, item 13);
  - sealed traces (0068, F1);
  - prompts embedded with their hash (Phase 6);
  - a content-hash lockfile and a public append-only log of package hashes (Phase 8).

  Proposal 1 adds only the public-key signature and the third party who checks it.
- **Proof of identity as an `opaque` value** (0067, item 7). `opaque` is built (milestone 2), and probe 7 shows the shape.
- **"Compute, then constrain" for model output:** `Llm.Extract` (0045, item 2), decoding through a type's own `Parse` (0067, item 12), and record invariants (0074, item 8).
- **Noir's `unsafe` and `// Safety:` as a report:** decision 0074, item 3, the ledger of what code rests on.
- **Post-quantum migration for `Std.Crypto`:** decision 0036's opaque key types and version byte.
- **A run tied to its code:** durable runs keep a hash of the code they run (0045, item 1).

## Claims tested against the compiler

All runs used `target/debug/cairn` (0.0.0). The files are only in the scratch folder.

1. **`Std.Crypto` isn't built** (probe 1). `using Std.Crypto;` is accepted, and `await Crypto.Sha256("hello".ToBytes())` gives `error[C0202]: unknown name 'Crypto'`.
2. **Proof of identity as a type works today.**
   - Probe 2: an `opaque record Over18` with a static question. `cairn run` printed `welcome did:example:1`.
   - Probe 7: checks with one C0231 warning, for the `todo("SD-JWT or mdoc")` verifier; `cairn test` passes both tests.
3. **Arithmetic traps** (probe 3). `long MulMod(long a, long b, long m) => (a * b) % m;` called with 4611686018427387903 and 3 gives `panic: integer overflow`, exit code 101. Field arithmetic in Cairn would need limbs.
4. **Binding a verifier costs `Ffi`** (probe 4).
   - With no `uses`: C0272, "the compiler can't see into JavaScript, so a binding can't claim to use nothing", with the fix "declare `Ffi`".
   - With `uses Ffi` on the `extern`: each caller gets C0261.
   - `cairn run --module zk=./zk.mjs` refused with exit code 2, "this program uses `Ffi`, which this run doesn't grant".
   - With `--grant Ffi` it printed `true` and `false`.
5. **A small bug found in passing** (probe 5): `uses Nothing` on an `extern` gives C0262 *twice* for the same span. The JSON output says `"errors":2`, and neither copy offers a fix. On a plain function (probe 8) it is reported once. Expected: one diagnostic, with C0272's fix ("declare `Ffi`").
6. **The Phase 4 roadmap card disagrees with decision 0036** on HMAC and HKDF (see "What Cairn has on cryptography today"). Found by reading, not by running.

## Sources

**Opened and read:**
- Trail of Bits, Frozen Heart in PlonK: https://blog.trailofbits.com/2022/04/18/the-frozen-heart-vulnerability-in-plonk/
- SoK on SNARK vulnerabilities (abstract): https://arxiv.org/abs/2402.15293
- Google's Longfellow announcement and repository: https://blog.google/technology/safety-security/opening-up-zero-knowledge-proof-technology-to-promote-privacy-in-age-assurance/, https://github.com/google/longfellow-zk
- Crescent and Longfellow compared: https://eid-privacy.github.io/wp0/2025/11/28/crescent-longfellow-showdown.html
- RFC 9901 (two parts of the page): https://www.rfc-editor.org/rfc/rfc9901.html
- OpenID4VC HAIP, final: https://openid.net/specs/openid4vc-high-assurance-interoperability-profile-1_0-final.html
- Chrome's Digital Credentials API post: https://developer.chrome.com/blog/digital-credentials-api-shipped
- EU age verification site and Annex B: https://ageverification.dev/, https://ageverification.dev/Technical%20Specification/annexes/annex-B/annex-B-zkp/
- Tech Policy Press on state companion-chatbot laws: https://techpolicy.press/what-12-state-companion-bot-laws-demand-of-ai-providers
- Ethereum Foundation on real-time proving and zkEVM security: https://blog.ethereum.org/2025/07/10/realtime-proving, https://blog.ethereum.org/2025/12/18/zkevm-security-foundations
- Succinct, real-time proving on 16 GPUs: https://blog.succinct.xyz/real-time-proving-16-gpus/
- zkLLM (abstract): https://arxiv.org/abs/2404.16109
- Anthropic, provable inference (FlashProve): https://www.anthropic.com/research/provable-inference
- Confidential computing on Hopper GPUs (abstract): https://arxiv.org/abs/2409.03992v4
- Proving the wrong program (abstract): https://arxiv.org/abs/2611.04701
- ZK-Eval and ZK-Coder (abstract): https://arxiv.org/abs/2509.11708v2
- Noir, unconstrained functions: https://noir-lang.org/docs/noir/concepts/unconstrained
- Cairo's home page: https://www.cairo-lang.org/
- noble-curves README: https://github.com/paulmillr/noble-curves
- Sigstore, Rekor v2 GA: https://blog.sigstore.dev/rekor-v2-ga/
- zkWasm README: https://github.com/DelphinusLab/zkWasm. It doesn't list which Wasm features are supported. The CCS 2026 paper's PDF would not open as text.

**From search results only:**
- The SoK's split by layer (99 in circuits, 95 under-constrained).
- The Bulletproofs and Girault Frozen Heart posts, and CVE-2022-29566.
- Zcash's counterfeiting flaw (I didn't follow a redirect to an unfamiliar domain, and the NVD page gave nothing).
- The Ethereum KZG ceremony's size.
- Groth16 and Circle STARK proof sizes and times (arXiv 2512.10020, the HFIPay paper).
- BN254 at about 100 bits (IETF pairing-friendly-curves draft, a Zellic report).
- Circomspect and Circom's `<--`.
- Leo, o1js, Lurk.
- Jolt.
- S-two on Starknet mainnet.
- RISC Zero and Boundless pricing.
- Folding schemes and Sonobe.
- zkWasm without floats, its Coq verification, and zkVM fuzzing (LACUNA, Arguzz).
- Wasm GC in Wasmtime 27 and 47.
- That no zkVM supports Wasm GC (the absence of results).
- `sp1-verifier` built for `wasm32-unknown-unknown`.
- The bb.js bundle size.
- EZKL's costs.
- opML.
- Attestation cost (the OpenPcc paper).
- The BBS draft's revisions and the W3C BBS cryptosuite.
- EUDI and the ECDSA-only constraint of secure elements.
- The EU blueprint's timeline.
- California SB 243 and New York's law.
- Longfellow's IETF slides (reviews, ISRG's implementation).
- C2PA (not used in a proposal).

**From memory:**
- The ZK basics, the constraint systems and the post-quantum classification.
- PLONK and Halo2 proof sizes, and the production status of Groth16 and Halo2.
- WebAuthn and mdoc using ES256.
- ECDSA P-256 in Web Crypto on every host.
- JOSE `alg` confusion.
- DSSE and in-toto.
- Cairo's `.cairo` extension.
- NaN bit patterns as Wasm's one nondeterminism.

### Summary

| # | Proposal | Verdict | Phase | Cost | Confidence |
|---|---|---|---|---|---|
| 1 | Run receipts: signed by the host, chained, checked by `cairn replay --verify`, optionally logged to a transparency log | Adopt | Format in 5, verify in 7 | 0 bytes in programs; ~2–4 KB of JavaScript loaded only on request; about a week | Medium-high |
| 2 | ECDSA P-256 verification in `Std.Crypto`, the algorithm set by the key's type; ECDH-ES P-256 with keys | Adopt | Milestone 6 (verify), 5 (decrypt) | A few hundred bytes of glue, only when used; days | High |
| 3 | Verified credentials (SD-JWT VC, mdoc) as proof-of-identity types in a package; ZK (Longfellow) presentations later behind the same call | Adopt later | After v0.1 (framework); ZK when a service must accept EU age proofs | 10–30 KB in programs that use it [estimate]; a ZK verifier of unmeasured size, outside the budgets | Medium (ZK part: low-medium) |
| 4 | A pure Wasm module (no imports, checked at load) bound with no `uses` | Adopt later | 8, or `extern`'s fourth cut | ~1 KB of loader; about a week | Medium |
| 5 | Five rules for any proof verifier, and no prover or setup in the toolchain | Adopt (design constraint) | Now | None | High |
| 6 | A model reply carries the provider's evidence; a grant can require it | Reserve now, build later | Fields in 5 and 6; checking after v0.1 | Fields only | Low-medium |
| 7 | "Not StarkWare's Cairo" in the FAQ and `llms.txt`; the benchmark watches for Cairo-isms; no ZK in the headline | Adopt | Now | An hour | High |
| — | Proving API, a generic ZK verify in `Std`, Cairn as a circuit language, a zkVM or zkWasm backend, zkML in the language, BBS+ now, pairing maths in Cairn, trusted setups, blockchain features, ZK in the positioning | Decline | — | — | High |

The short answer to the maintainer: **only a small piece, and later.** Cairn should be able to *check* a zero-knowledge proof that someone else made (a person's age credential, and someday a model provider's proof), with the verifier pinned and the statement bound. It should never prove anything itself. The near-term work that delivers "verifiable" for AI software isn't ZK: it is signed run receipts that replay can check, plus the P-256 verification that real identity formats need.
