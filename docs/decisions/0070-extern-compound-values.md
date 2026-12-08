# 0070: `extern` as built, second cut: records, lists, options and `Result<T, JsError>`

- Status: accepted (v0)
- Date: 2026-12-07

## Context

Decision 0069 built `extern`'s first cut: checked bindings, and numbers, `bool`, `string` and `void` crossing. Chapter 7's table says how the rest crosses, and decision 0068 how it must be checked: never converted, each value read once, only an object's own properties, with limits and no panic from input. This record says how the second cut builds that, and what it settled.

A Wasm GC value can't be read from JavaScript, and a JavaScript object can't be read from Wasm, so something has to take each value apart on one side and build it on the other.

## Decision

- **Between the module and the loader, a value travels in a plain form**: a list or a tuple as an array of its items, a record as an array of its fields in order, an enum with no data as its case's number, `None` as `undefined`, a `Result` as `[tag, value]`, and numbers, booleans and strings as themselves. The code generator makes two functions for each type that crosses, one that takes a value apart into the form and one that builds it back, from fourteen small imports (make an array, push, read at an index, length, and the number conversions).
- **The loader turns the plain form into chapter 7's shapes, and back, from descriptors** in the `cairn.externs` section: one line of JSON for each binding, with its parameters' and result's types, and a last line with the records and enums they name. That is the one place a value from JavaScript is checked, so decision 0068's rules are kept there:
  - nothing is converted: an `int` is a whole number in range, a `bool` a boolean, an enum case one of its names;
  - each property is read once, into the copy, and the copy is what is checked and what Cairn gets; a getter that answers `7` and then `"seven"` is read once, and Cairn sees `7`;
  - only an object's own properties count: a polluted `Object.prototype.Coupon` is no coupon;
  - a list may hold a million items and a value may nest 64 deep; past either, it doesn't fit;
  - what goes out is a fresh copy, its properties defined rather than set, so a setter on `Object.prototype` sees nothing.
- **Going out, a record is an object with its fields, and a `None` field is left out**; an enum case is its name; a `Result` is `{ ok, value }` or `{ ok, error }`; a list or a tuple is an array.
- **`Result<T, JsError>` as a binding's result makes JavaScript's failures values**: an exception is `Err(JsError(name, message))`, and a value that doesn't fit is `Err(JsError("TypeError", ...))` naming where (`at .Cents`). Any other binding panics on either, naming the binding and the place, as decision 0069 kept open: chapter 7's rule stands.
- **`JsError(string Name, string Message)` is a record the language declares**, unless the program declares its own type of that name: it can be read, printed, compared and made like any record.
- **An option inside an option can't cross** (C0274): JavaScript's `undefined` would be both `None` and `Some(None)`.
- **Left for the next cut**: maps and sets, enums with data, generic records, `Bytes` (copied, decision 0068), functions handed over, `async extern`, `extern class`, `JsValue`, npm packages. Each is refused with C0301, naming it, and the fuzzer lists them as known gaps.

## Why

- **Arrays and numbers between the module and the loader** keep the Wasm side small and the same for every type, and put every check in one function that reads a descriptor, where decision 0068's rules can be held and tested once, rather than in code generated for each type.
- **Fields in order, not by name**, so the module never compares strings to build a record, and the loader, which knows the names, is the only part that reads JavaScript's objects.
- **`Err` for a wrong shape as well as an exception**: to the program both mean the JavaScript didn't do what its binding said, and a binding that can fail says so in its type.

## Consequences

- `run/extern-values` crosses records, lists, options, tuples, enums and `Result`s through `JSON`, and runs on every host CI promises.
- `crates/cairn/tests/bindings.rs` holds a polluted `Object.prototype` and a getter that changes between reads against the loader.
- Chapter 7 says what this cut crosses; C0274 gains the option inside an option.

## Open

- Whether a record with a field the program doesn't know (JavaScript gave more) should be refused; today extra properties are ignored, as TypeScript's structural types would.
