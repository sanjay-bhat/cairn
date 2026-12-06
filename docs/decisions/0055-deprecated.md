# 0055: `[Deprecated]`, with `use:` for the fix

- Status: accepted (v0)
- Date: 2026-12-06

## Context

The roadmap took `[Deprecated("use X")]` from C++'s `[[deprecated]]` on 3 December, for Phase 4's milestone 4: a declaration on its way out warns at every use, with a fix when the replacement is a rename, which `cairn fix` applies. Code, and the agents that write it, then follow a library as it changes, rather than finding out when the old name is removed.

Until now the checker read no attribute at all: `[Obsolete]` or `[Deprecated]` on a function did nothing, silently.

Every language has this, under one of two words. Rust (`#[deprecated(note, since)]`), Java and Kotlin (`@Deprecated`, Kotlin's with `ReplaceWith`, which IntelliJ applies), C++ (`[[deprecated]]`), Swift (`@available(*, deprecated, renamed:)`), Python (`@warnings.deprecated`, PEP 702) and TypeScript's JSDoc (`@deprecated`) say *deprecated*. C# says `[Obsolete(message, error)]`, and its second argument makes a use an error.

## Options and decision

Three questions, each chosen by the maintainer.

**The word.** `[Deprecated]`, with a certain fix for `[Obsolete]` *(chosen)*; `[Obsolete]`, C#'s, since Cairn's syntax is C#'s; or both. *Deprecated* is nearly every language's word and already the roadmap's. A model with C# habits that writes `[Obsolete]` is told and fixed, as Cairn already does for other languages' names (decision 0045).

**The replacement.** A message and an optional `use:` *(chosen)*; the name read from the message ("use X"), as the roadmap first wrote it; or a message only. Reading it from the message gives no fix for a message worded differently, and checks no typo. `use:` is checked, like Kotlin's `ReplaceWith` and Swift's `renamed:`.

**Severity.** Always a warning *(chosen)*; or a warning with `error: true`, as C# allows. The next step after a warning is removing the declaration, which is already an error with the same fix, so a second stage adds an option and nothing a program needs.

## The rules

```cairn
/// What the customer pays.
[Deprecated("Totals now include tax.", use: "TotalWithTax")]
public Money Total(Order order) => Subtotal(order);
```

- **What can be marked:** a function, a method, a type (record, class, enum or interface), a field or a property. Anything else (a parameter, a constructor, a test, a case) is C0254.
- **The arguments:** an optional message, then an optional `use:`, each a string written out, with nothing in braces. Anything else is C0254.
- **Every use is warning C0253**, with the message. Uses inside a declaration that is marked too, and in the marked declaration's own doc comment, aren't warned about: code on its way out may use what goes with it, and a doc example shows the old way.
- **`use:` names a declaration beside it:** in the same namespace for a function or a type, a member of the same type for a member. Then the old name can be switched to the new one exactly where it is written, `Shop.Orders.Total` to `Shop.Orders.TotalWithTax` and `order.Size()` to `order.Count()`, with no `using` to add. A `use:` that names nothing beside it, or the declaration itself, is C0254.
- **The fix is certain** when switching can't change what a call means. The replacement takes the same parameters, their types and their names (a call can name its arguments), none with a default value; returns the same type; has as many type parameters; uses the same capabilities; is no less visible; and the file where the use is written declares nothing else by its name, which the switched call could mean instead. A field's or property's replacement needs the same type. Then `cairn fix` applies it. Otherwise it is a guess, with a note saying why; a type's replacement is always a guess.
- **`[Obsolete]` and `[deprecated]` are C0255**, with a certain fix to `[Deprecated]`.
- **The interface shows it whole** (decision 0040): `[Deprecated("Totals now include tax.", use: "TotalWithTax")] public Money Total(Order order);`, so an agent reading a namespace's interface sees what not to use, and what to use.

## Why

- **"Your model writes."** A model's knowledge of a library is a snapshot. A deprecation it can read in the interface, a warning that names the replacement, and a fix it can apply without judgement keep generated code on the current API. Agents already apply certain fixes with `cairn fix`.
- **A checked name.** `use:` is resolved when the attribute is checked, so a typo or a rename of the replacement is an error at the attribute, not a fix that breaks later.
- **Certain means certain.** The milestone's review found three ways a first, looser rule (types only) let `cairn fix` change what a program does without a word: parameters swapped under the same types, a default the replacement lacks, and a name the caller's own file also declares. Each is now a guess, with a corpus program.
- **Beside it, so the edit is exact.** Allowing a replacement in another namespace would make the fix add a `using` or a qualified name, and could make the short name mean two things (C0239). Within one namespace or one type, changing the one name is the whole edit.

## Consequences

- C0253, C0254 and C0255 are new, each with a corpus program; `docs/errors.md` has their rows.
- The uses are found as `references` finds them, after the checks (`deprecated.rs`, called from `db.rs`), so the warnings reach `cairn check`, the language server, `cairn mcp`'s `check` and `cairn fix` together, in a single file and across a project's files.
- The printed interface shows an attribute's literal arguments.
- The standard library marks nothing yet. When a member of it changes its name, its table gains the same flag.

## Open

- A replacement in another namespace, with a fix that writes its full name: if libraries need it.
- `since:` with a version, as Rust has: when packages have versions (Phase 8).
- Deprecating a record's positional field, a parameter or an enum case.
