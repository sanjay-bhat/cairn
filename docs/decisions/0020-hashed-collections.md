# 0020: `Map`, `Set` and `Deque`: their members, and what can be a key

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Chapter 2 lists `Map<K, V>` and `Set<T>` as insertion-ordered hash collections, and the examples use `seen.Get(x)`, `seen[n] = i`, `visited.Add(next)` and a `Deque`. As with lists (decision 0018), the members were never written down. A hash collection also needs a rule for which types can be keys, and the spec's `Hashable` and `Equatable` interfaces had no meaning yet.

## Decision

**Keys are compared with `==` and hashed to match.** So a key is a type that `==` compares by value all the way down (decision 0015): numbers, `bool`, strings, tuples, records, enums, and Options and Results of those. A class (compared by identity), a list, a map, a set or a function can't be a key: error C0229. Nothing has to be declared: a record can be a key because of what it is.

**`Map<K, V>`** remembers the order keys were first added.

| Member | Result | Notes |
|---|---|---|
| `["a": 1, "b": 2]`, `[:]`, `Map<K, V>()` | | A literal, an empty one, an empty one with the types spelled out |
| `map[key]` | `V` | Panics when the key is missing; use `Get` when it may be |
| `map[key] = value` | | Adds or replaces; `map[key] += 1` reads then writes |
| `Get(key)` | `V?` | |
| `ContainsKey(key)`, `Remove(key)` | `bool` | `Remove` says whether the key was there |
| `Count`, `IsEmpty` | `int`, `bool` | |
| `Keys`, `Values` | `List<K>`, `List<V>` | New lists, in insertion order |
| `Clear()` | `void` | |

`foreach ((key, value) in map)` goes in insertion order. Two maps are `==` when they have the same keys with equal values, whatever the order. A map prints as its literal.

**`Set<T>`**: `Set<T>()`, `list.ToSet()`, `Add(x)` (true if `x` is new), `Remove(x)`, `Contains(x)`, `Count`, `IsEmpty`, `Clear()`, `ToList()`, and `foreach` in insertion order. Two sets are `==` when they hold the same elements. A set prints as `Set[1, 2]`.

**`Deque<T>`** is a queue with two ends: `Deque<T>()`, `PushBack(x)`, `PushFront(x)`, `PopFront()`, `PopBack()`, `PeekFront()`, `PeekBack()` (the last four give a `T?`), `Count`, `IsEmpty`, `Clear()`, `ToList()`, and `foreach` from front to back. It prints as `Deque[1, 2]`.

A loop over a map or a set walks the entries that were there when it started: the body can add and remove without upsetting it, an entry added in the loop isn't visited, and one removed before its turn (by `Remove` or `Clear`) is skipped. A loop over a deque, like one over a list, follows it as it changes, so pushing in the loop can keep it going.

## Why

- **No `Hashable` to implement.** The compiler already generates `==` for value types; it generates the matching hash the same way. A hand-written hash that disagrees with `==` is a classic bug, and one an agent can't see in review. The `Hashable` and `Equatable` names stay reserved for a type that needs its own rule.
- **Classes aren't keys** because their `==` is identity, and Wasm GC gives an object no stable number to hash. A class that should be a key is usually a record.
- **Insertion order** makes output and tests repeatable, which matters for record and replay (decision 0016). The table is an array of entries in order plus an index into it, the layout Python and V8 use.
- **`map[key]` panics** for the same reason `list[i]` does: `Get` is there when missing is an ordinary answer.

## Consequences

- `Set[1, 2]` and `Deque[1, 2]` are the first values that don't print as code that makes them: there's no set or deque literal. That's a gap in decision 0015's rule, accepted for now.
- A float key works but is rarely wise: `NaN` is never equal to itself, so it can be added and never found.

## Open

- `Hashable` and `Equatable` for a type's own rule, and through them classes as keys.
- Set operations (`Union`, `Intersect`), `Map.GetOrAdd`, and literals for sets.
- Comparing two deques with `==`.
