# 0150: Keys that sign and seal, and that the program can't read

- Status: accepted (v0); it builds the keyed half of [0036](0036-cryptography-from-the-platform.md), and adds a rule to [0100](0100-a-key-is-used-not-read.md)
- Date: 2026-12-31

## Context

0036 settled what `Std.Crypto` offers: every algorithm the platform's own, a key that is no bytes, a nonce nobody supplies. The half without a key was built in Phase 4. The half with one waited for `Secret<T>`, which came with 0100, and then for nobody in particular. So a Cairn program couldn't check that a webhook was really sent by the shop's payment service, or keep a note that whoever steals the database can't read. The last readiness score counts both among what is missing.

0100 also left something to settle. The host sends a secret to the hosts named for it, and nowhere else. If any secret could be a key as well, a program could ask for the tag of a message under a password that was only meant for `api.example.com`. Whoever has one tag of a short password can try passwords against it for as long as they like, on a machine of their own. The host would have given away what it was keeping.

## Options

For which secrets may be keys:

1. **Any of them.** Nothing to write down. It opens the hole above.
2. **Any of them, if they are long enough.** A length says little: thirty letters can be a sentence.
3. **The host says so, beside or in place of a host:** `WEBHOOK_KEY = "crypto:hmac"`. One more word to know, said by whoever hands the key over.

For what is built now: everything 0036 lists, or the three that programs ask for.

## Decision

**The third, and the three.**

| | Algorithm | Makes | Checks |
|---|---|---|---|
| `HmacKey` | HMAC-SHA-256 | `Sign(message)`: 32 bytes | `Verify(message, tag)` |
| `AeadKey` | AES-256-GCM | `Seal(data, context)`, with `uses Random` | `Open(sealed, context)`: a `Result` |
| `SigningKey` | Ed25519 | `Sign(message)`: 64 bytes | its `PublicKey()`, an `Ed25519PublicKey` |

- **Each is made from a `Secret<string>`** and shows as `HmacKey(***)`. `Import` answers a `Result`: `BadKey` for a text that is no key of the kind, `Refused` for one that the host holds for something else, with what would change that. Neither says anything of the text.
- **A host names what a key is for:** `crypto:hmac`, `crypto:seal` or `crypto:sign`, in `[run.secrets]`, in `--secret` and in `instantiate({ secrets })`, alone or with hosts beside it. One held for tags can't seal. A key that goes nowhere has no host at all, so no request can carry it. A secret that the program made itself, with `Secret.Of`, may be any key: the program has its text anyway.
- **A key too short to be one is refused.** An HMAC's has at least 16 bytes. The other two have 32, in base64 of either kind or in hex, which is what `openssl rand -base64 32` writes. A password isn't either.
- **What `Seal` gives back is one value:** the byte 1, a nonce of 12 bytes, and what was sealed with its tag. The byte is part of what is authenticated, so the format can change later without an old value being read as a new one, or the reverse. The nonce always comes from the host's own generator. The seeded one that tests use would give the same nonce twice, which breaks this cipher.
- **`context` has to be written.** It says what the value is and whose: `$"note {id}"`. A sealed value that is moved to another person's row doesn't open there. An argument that may be left out is one that is left out, so it can't be. It is a text and not bytes, which 0036 had sketched: it is always written in the source.
- **`Rejected` says no more than that:** wrong key, wrong context or one changed bit are the same answer.

**`Std.Encoding` comes with it:** `Hex` and `Base64`, both kinds. A tag arrives in a header as text, and a sealed value leaves in one. It is written in Cairn, since nothing in it is secret by then. It is strict: base64 is read in one spelling only, and `Decode` answers `None` to any other. Two texts that mean the same bytes are how a check on the text gets passed by. Hex is written in small letters and read in capitals too, as services write it both ways: compare the bytes, not the text.

## Why

- A webhook is the commonest reason for a program to hold such a key. The checks people write by hand compare two texts with `==`, whose time says how far they agree. `Verify` is the only way offered here.
- The rule about hosts is the one that 0100 has already: whoever hands a secret over says what it is for. It costs a word, and the message that refuses says which.
- An invalid host was refused before, and `crypto:hmac` was one. So no `cairn.toml` that worked means anything else now.

## Consequences

- `CryptoError` has two more cases. It is one of the library's errors, which may grow, and every `match` on one has a `_` (0110).
- Changing a key is the program's to do: open with the new one, and with the old one if that says `Rejected`. The docs show it.
- The loader carries this only in a program that uses it.

## Open

- **Left out, and still 0036's:** keys made by the program (`Generate`, with `Export`), a key made from a key (HKDF), sealing to somebody's public key (HPKE), and hashing passwords. Each waits for a program that needs it. A password must not be hashed with any of the above.
- **AES-GCM with a nonce drawn at random** is good for some four billion messages under one key. Nothing counts them.
