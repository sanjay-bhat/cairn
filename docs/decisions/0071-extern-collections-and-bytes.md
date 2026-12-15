# 0071: `extern` as built, third cut: maps, sets, enums with data, generic records and `Bytes`

- Status: accepted (v0)
- Date: 2026-12-08

## Context

Decision 0070 crossed records, lists, tuples, options, enums with no data and `Result`s, and left the rest of chapter 7's table for later: maps and sets, enums with data, generic records, `Bytes`, functions handed over, `async extern`, `extern class` and `JsValue`. Those split in two. The first five are values, built from what 0070 built: a plain form between the module and the loader, and a loader that checks what comes in and builds what goes out. The last four are handles, a JavaScript object or function that Cairn holds as an `externref`, and their questions (when a function handed over stops working, what a cancelled promise does, what reading a `JsValue` needs) are their own. This record is the values.

Three things in it weren't settled by the table:

- A `Map` or a `Set` is read through its own methods, which a binding's JavaScript can replace on the prototype, or override on a subclass, after the loader has started. Decision 0068 holds the loader to reading an object's own data and nothing it inherits.
- A map whose keys JavaScript can't compare as Cairn does comes as an array of pairs, and the table says a key given twice is refused. Something has to compare keys before Cairn builds the map.
- Decision 0068 made `Bytes` handed to an `extern` a copy, without saying how big one may be.

## Decision

- **A map, a set, an enum with data and `Bytes` cross as chapter 7's table says**:
  - a `Map<K, V>` or a `Set<T>` whose key is a string, a whole number, a `bool` or an enum with no data is a JavaScript `Map` or `Set`, in the order of the Cairn value; any other is an array of `[key, value]` pairs, or of items;
  - an enum with data is `{ kind: "Case", ...fields }`, a case without data `{ kind: "Case" }`, and a `None` field is left out, as on a record;
  - a generic record crosses as the record its type arguments make: `Box<int>` is an object with an `int` where `Box<string>` has a string;
  - `Bytes` is a fresh `Uint8Array` going out, and a `Uint8Array`'s contents copied into a new `Bytes` coming in. Neither side ever holds a view of the other's memory.
- **Between the module and the loader**, as in decision 0070: a map is `[keys, values]`, two lists in its order; a set its items; an enum with data `[case, ...fields]`; a `Bytes` itself, which the loader copies through the functions the module already gives hosts for buffers.
- **A `Map`, a `Set` or a `Uint8Array` is known by asking the engine, and read with the built-ins the loader took when it started**: whether a value is a `Map` is whether `Map.prototype`'s own `size` getter accepts it, and its entries come from `Map.prototype.entries` as it was then. A subclass's `size` or `entries`, a replaced `Map.prototype.entries` or `Array.prototype[Symbol.iterator]`, or a `length` defined on the array itself, change nothing Cairn gets. The loader reads its own arrays by index, never through an iterator, and makes a `Uint8Array` without `slice`, which would ask the array for its `constructor`.
- **Coming in, a key given twice is refused**, as a value that doesn't fit: the loader writes each checked key as text that is equal exactly when the keys are equal in Cairn, and stops at the second.
- **`Bytes` from JavaScript may be 256 MB**, what the module's buffers may hold; past that, the value doesn't fit. A map or a set, like a list, may hold a million entries.

## Why

- **The table was already the contract**, published in chapter 7 since decision 0049: this cut builds it. What it adds is how the loader reads JavaScript's collections without running JavaScript's code, which decision 0068 asks of every read.
- **The engine's own getters as the test of what a value is**: `instanceof` and `Symbol.toStringTag` can be answered by the value, and a getter taken from the prototype at load time can't be. It throws on anything that isn't the real thing, so a forged `Map` is refused, and a real one with methods overridden is read as what it holds.
- **Keys compared as text in the loader**, not as values in the module: the loader is already the one place a value from JavaScript is checked, and a duplicate found there is an `Err` with a path, like any other value that doesn't fit. Found in the module, it would be a panic with no path.
- **A copy of `Bytes` each way**, as decision 0068 already said: a view of the module's memory kept by JavaScript would read what Cairn writes afterwards, or freed memory.

## Consequences

- `run/extern-collections` sends each of them to `Object.freeze`, which hands back what it was given, shows what went out through `JSON.stringify`, and reads wrong shapes through `JSON.parse`, on every host CI promises.
- `crates/cairn/tests/bindings.rs` gains a host whose binding returns a `Map` subclass that lies about its size and entries, replaces `Map.prototype.entries`, `Set.prototype.values` and the array iterator before it returns, defines a `length` on a `Uint8Array`, and keeps a `Bytes` it was handed: Cairn gets what each holds, none of what was replaced is called, and what JavaScript kept is a copy.
- The second cut's loader read descriptors by destructuring, through the array iterator; it reads them by index now.
- Chapter 7 says what this cut crosses. What is left for the fourth cut: functions handed over, `async extern`, `extern class` and `JsValue`. `Buffer<T>` other than `Bytes`, and `Deque<T>`, which chapter 7's table doesn't name, are still refused with C0301.

## Open

- Whether `Buffer<T>` other than `Bytes` should cross as the matching typed array, copied like `Bytes`.
- Whether a JavaScript object should be accepted for a `Map<string, V>`, as a TypeScript author might write one; today only a `Map` is.
- **Globals on workerd**: a binding reaches a global through the global object's own properties only (decision 0069), and workerd puts some on the global's prototype, `structuredClone` among them, so `[Js("structuredClone")]` can't be bound there. Whether to also look along the global object's own prototypes, up to but not including `Object.prototype`, is a question for the fourth cut, which binds the host's functions.
