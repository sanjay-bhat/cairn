# 0076: Names from stone: Dolmen for the framework, and Lintel, Quarry and Basalt kept

- Status: accepted (v0)
- Date: 2026-12-12

## Context

Decision 0044 put an official framework for AI services and agents after v0.1, in its own repository, and left its name open. On 12 December 2026 the maintainer asked what it would be called, and suggested a synonym of stone or rock, since a cairn is a pile of stones. The maintainer then noted that, as stones are stacked into a cairn, several frameworks could stand on Cairn. Decision 0044 already expects that: "the standard library keeps whatever two frameworks would both need".

Names already well known in AI or developer tools were set aside:

| Name | Already used by |
|---|---|
| Bedrock | Amazon's AI service |
| Granite | IBM's AI models |
| Keystone | KeystoneJS |
| Slate | Slate.js |
| Pebble | several projects |
| Flint | several projects |
| Tor | the Tor network |
| Rock | too close to Rocket, Rust's web framework |
| Basecamp, Trailhead | 37signals, Salesforce |

Some stone words read badly for something one builds on:

- **Scree** and **Talus**, loose rock on a slope, sound unstable.
- **Cobble** suggests "cobbled together".
- **Menhir**, a single standing stone, suggests a monolith.

## Decision

Chosen by the project's owner.

1. **The framework of decision 0044 is Dolmen.** A dolmen is two or more standing stones with a capstone across them, built as shelters some 5,000 years ago: a stone frame one puts a roof on. A cairn marks the trail, and a dolmen is what one builds to shelter in. It settles decision 0044's first open question; when and how the framework is built is unchanged.
2. **Lintel, Quarry and Basalt are kept for Cairn**, for another framework, a tool or a feature. Each gets a suggested use, which is settled, or changed, by the decision that starts that work:
   - **Lintel**, the stone beam across a doorway, for the framework for user interfaces after v0.1 (Phase 10's signals), the doorway people walk through, as Dolmen is the shelter for services and agents.
   - **Quarry**, where builders get their stones, for the place packages come from: the public log of package hashes and the index that Phase 8's package design brings.
   - **Basalt**, the hard volcanic rock under everything, for the host that runs Cairn outside JavaScript, after v0.1 (decision 0046's Wasmtime and components).
3. **No name is a promise of the work.** Keeping a name says what to call something when it comes, not that it will. A use that turns out to be wrong keeps the name for a better one.

## Why

- **A family of stone names keeps the ecosystem recognisable.** It matches the brand: the cairn logo, and on the site the trail, pebbles and the summit register (decision 0058).
- **Short, concrete and rare in software** suits a name a model must write and a person must search: `dolmen` is a small npm package and free on crates.io, and none of the four is a major project's name. Cairn packages come from git and npm releases are scoped (`@cairn-lang`), so a small package of the same name doesn't block one.
- **Naming the framework now** costs nothing, lets the roadmap and the docs say "Dolmen" in place of "the framework", and settles a question decision 0044 left open.

## Consequences

- The roadmap names Dolmen in its card for after v0.1.
- Nothing is registered, created or published by this record. A repository, package names and a trademark search come when each piece's work begins, each with the maintainer's agreement, as decision 0044 says of the framework's repository.
- What Cairn calls a package (the maintainer's thought of stones stacked into a cairn suggests "stones", as Ruby has gems and Rust crates) is left to Phase 8's package design.

## Open

- A trademark search for each name before it is used publicly.
- Whether the package index and the hash log are one service (Quarry) or two.
