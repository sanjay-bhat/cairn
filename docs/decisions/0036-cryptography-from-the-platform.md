# 0036: Cryptography comes from the platform, behind an API that is hard to misuse

- Status: accepted (v0)
- Date: 2026-12-03

## Context

Software that models write handles secrets from its first day: an API key, a session token, a customer's data at rest. A language that says "your product can safely run" (decision 0032) has to offer encryption that is safe when the author is an agent that has read a thousand wrong examples of it. The maintainer asked for an encryption and decryption package as a feature of the language, and an independent security review compared three ways to provide one.

Cairn programs run on WebAssembly GC through a JavaScript loader, in browsers, Node, Deno, Bun and edge workers (decision 0003). Each of those hosts has a Web Cryptography API; which algorithms each one offers was not confirmed for all five (see Open).

## Options

**A. Host functions over the platform's Web Crypto.** The algorithms are native code that browser and runtime vendors maintain and have audited, with hardware acceleration. Keys can stay outside the program as handles the program can't read. A few hundred bytes of glue for each function. It is asynchronous only, and it has no modern password hash on every host.

**B. The algorithms written in Cairn.** No dependency, and it would show off the language. But a WebAssembly engine may compile a branch or a table lookup so that its timing depends on the data, and Cairn's checked arithmetic adds branches that depend on secret values. Timing that depends on a key leaks the key. This is how languages end up with broken cryptography.

**C. An audited Rust or C library, compiled to a second module.** Any algorithm, and good speed. But tens to hundreds of kilobytes against a 20 KB budget for hello world (decision 0007), a dependency to track for advisories, keys inside the program's memory, and still WebAssembly, so still no promise of constant time.

## Decision

**A, as `Std.Crypto`.** C is kept for one job the platform can't do everywhere: hashing passwords with Argon2id, as a module loaded only by programs that use it, after v0.1. B is refused for anything that touches a key.

### Rules that make misuse hard

These matter more than the choice of algorithms.

- **A key is not bytes.** `AeadKey`, `SigningKey` and `KeyPair` are opaque: backed by a handle the host holds, with no accessor, printing as `AeadKey(***)`, redacted in traces like `Secret<T>`. Taking the bytes out is one explicit call, `Export()`, which returns a `Secret<Bytes>` and stands out in a review.
- **The caller never supplies a nonce.** `Seal` draws a fresh one and returns a single `Bytes`: a version byte, the nonce, the ciphertext and its tag. `Open` takes that value back. There is no parameter to reuse by mistake. The version byte is part of what is authenticated (it goes into the additional data with the context), so changing it makes `Open` fail and can't make it choose a weaker reading.
- **Nonces and keys never come from a recording.** `Random` is recorded and replayed so that tests repeat (chapter 3). A nonce or a key drawn from a replayed stream would be the same nonce or key twice, which breaks AES-GCM outright. `Seal`, `SealTo` and key generation always draw from the host's generator, in a replay too; what a replay records and compares for them is that the call happened, not its bytes. The sealed value therefore differs from run to run, and a test compares what `Open` gives back.
- **Decryption is all or nothing.** `Open` returns a `Result`; a wrong key, a wrong context or one changed bit is `Err(CryptoError.Rejected)`, never part of the plaintext.
- **No algorithm names in strings.** One default for each job. The version byte in a sealed value is how the default changes later without breaking old data.
- **Secrets aren't compared with `==`.** Tags and MACs are verified by the host; `Crypto.Equal(a, b)` doesn't compare the bytes itself, since code compiled to WebAssembly can't promise how long a comparison takes: it has the host compute an HMAC of each side under a key made for that one call and compares the two results, so the time taken says nothing about where the inputs differ.
- **Passwords take no parameters.** The library chooses the cost and stores it in the hash.

### What it offers

| Job | Default |
|---|---|
| Encrypting with a key | AES-256-GCM, with optional context that must match to open |
| Hashing | SHA-256, SHA-512 |
| Proving a message is unchanged | HMAC-SHA-256, with a `Verify`, not a compare (keyed: Phase 5) |
| Making keys from a key | HKDF-SHA-256 (keyed: Phase 5) |
| Signing | Ed25519 |
| Encrypting to someone's public key | HPKE (RFC 9180) in base mode, with X25519, HKDF-SHA-256 and AES-256-GCM, as one `SealTo` call. It hides the message from everyone but the receiver; it doesn't say who sent it, so a message that must be from someone is also signed |
| Random bytes and ids | the host's generator |
| Hashing a password | Argon2id (after v0.1); until then PBKDF2 with a fixed count, named `Pbkdf2` so nobody takes it for the default. Some hosts cap the count (Cloudflare Workers is recalled as capping it at 100,000, not confirmed), so the count is the highest every supported host allows, which is lower than current advice |

### What it leaves out

Encryption without authentication in any form (CBC, CTR, ECB). RSA with PKCS#1 v1.5. MD5 and SHA-1. A nonce or IV chosen by the caller. Streaming, at first. Any keyed algorithm written in Cairn.

### Permissions

Whatever draws randomness (`Seal`, `SealTo`, generating a key, `RandomBytes`, and hashing a password, which draws its salt) declares `uses Random`: the capability exists (chapter 3), and is already recorded for replay, so tests stay repeatable. Hashing, HMAC, verifying and `Open` give the same answer for the same input: they are host calls, asynchronous, and need no capability.

### How it reads

```cairn
using Std.Crypto;

async Result<Bytes, CryptoError> Protect(AeadKey key, string note) uses Random {
    // The nonce is drawn inside Seal and travels in the result.
    return await key.Seal(note.ToBytes(), context: "notes/v1".ToBytes());
}

async Result<string, CryptoError> Reveal(AeadKey key, Bytes sealed) {
    // A wrong key, a wrong context or one changed bit: Err(CryptoError.Rejected).
    let plain = await key.Open(sealed, context: "notes/v1".ToBytes())?;
    return plain.ToText().OkOr(CryptoError.NotText);
}

// A key from the environment arrives as a Secret, and stays one.
async Result<AeadKey, CryptoError> LoadKey() uses Env {
    let raw: Secret<string> = Env.Get("NOTES_KEY")?;
    return await AeadKey.Import(raw);
}
```

The names are a sketch. The record that designs the v0.1 standard library (Phase 4) settles them.

### When

- **Phase 4**, with `async` and host bindings: the record of the v0.1 standard library lists `Std.Crypto`; hashing, verifying a signature and `RandomBytes` can ship, since none holds a secret key. HMAC and HKDF take a key, so they wait for Phase 5 with the rest.
- **Phase 5**, with `Secret<T>`, `Env` and enforced `uses`: everything that makes or holds a key. No keyed API exists before the type that keeps keys out of logs.
- **After v0.1**: Argon2id, and a public-key `SealTo` that is a hybrid of X25519 and ML-KEM-768 behind the same call.

## Why

- **The safest implementation is the one already on the machine**, audited by the people who ship it, and it weighs nothing.
- **Agents copy what they have seen**, and most examples of cryptography they have seen pass a nonce, pick a mode by name and compare with `==`. An API with none of those parameters can't be called wrongly in those ways.
- **Constant time can't be promised in WebAssembly**, by Cairn or by a library compiled to it. The platform's native code is written to take the same time whatever the key, and is the only place where that is anyone's job; this record relies on that work and can't check it.
- **Post-quantum is a matter of dates, not design.** AES-256, SHA-2 and HMAC are already considered safe against a quantum computer; only signing and key exchange change. Checked on 3 December 2026: Ed25519 and X25519 are in the Web Crypto of all three browser engines and of Node; ML-KEM and ML-DSA are in a draft ("Modern Algorithms in the Web Cryptography API"), behind a flag in Chrome and opt-in on Cloudflare Workers, and not everywhere. The version byte and the opaque key types are what let them arrive without a change to programs.

## Consequences

- Nothing ships now: Phase 3 has no `async` and no host bindings. This record sets the design and the order.
- The standard library gains a namespace whose every keyed function is asynchronous, because the platform's are.
- AES-GCM with random nonces has a limit on how many messages one key may seal (about four billion). The documentation says so, and key rotation is part of the API before that matters; a nonce-misuse-resistant mode can later sit behind the same two calls.
- A host without Web Crypto (none of the five today) can't run a program that uses `Std.Crypto`; feature detection (chapter 7) says so when the module loads.
- Password hashing before Argon2id is weaker than it should be, and is named so that it isn't mistaken for the answer.
- AES-GCM doesn't commit to its key: a sealed value can be built that opens under two different keys, to two different messages. `Seal` is for keeping data secret and unchanged between people who hold the key honestly. Where someone hostile may choose the key (a report of abuse, a file addressed by its ciphertext), it is the wrong tool, and the documentation says so.
- What `SealTo` protects today can be recorded and read later by someone with a large quantum computer, because X25519 would fall to one. Data that must stay secret for many years should not rely on `SealTo` until the hybrid with ML-KEM-768 arrives.

## Open

- Whether deterministic host calls (hashing) should be callable from a function that isn't `async`.
- The exact names, with the rest of the v0.1 standard library.
- Whether `Export()` needs a capability of its own.
- Platform support for Deno, Bun and edge workers was not confirmed for every algorithm on the date above; check each before Phase 4 promises it.
