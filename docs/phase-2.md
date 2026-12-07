# Phase 2 plan: heap data on Wasm GC

Phase 1 compiles numbers, booleans, strings and control flow. Phase 2 adds the data that lives in memory: records, classes, enums, tuples, generics, interfaces, closures, the core of the standard library (`Option`, `Result`, `List`, `Map`, `Set`), and `Buffer<T>`/`Bytes` for sharing bytes with JavaScript. It's done on the `phase-2` branch and merged to `main` when the phase is done.

The roadmap's goal: **two-sum, BFS on a grid and a linked list run, and bytes reach JavaScript without a copy.** In the repository that means `examples/02-two-sum.crn`, `examples/04-bfs-grid.crn` and `examples/06-generics.crn` run and print the right thing.

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Objects** | Records, classes, enums with data and tuples as Wasm GC structs: constructors, fields, methods, properties, class fields that change, `with`, `match` and `is` on cases (nested too), `==` by value, and printing values | A linked list written as an enum runs; records and enums print and compare by value |
| **M2. Generics and interfaces** | Generic functions and types compiled once per type (decision 0004), `where` bounds, interfaces with default methods and `extend`, interface values that carry their implementation | `Largest<T>` runs for `int` and a record; a `List<Display>`-style mix of types works through an interface |
| **M3. Standard library core** | `Option` and `Result` with `?`, `??` and `?.`; `List<T>` and list literals; `foreach` over lists; more string methods; number formats like `{x:F2}`. The standard library gets real signatures, so the checker is strict about it too | Programs using `Option`, `Result` and `List` compile with no C0301 |
| **M4. Closures and hashed collections** | Lambdas that capture variables, functions as values, list methods that take a function (`Where`, `Any`, `MaxBy`, `Sort`), `Map`, `Set` and `Deque`, `Hashable` and `Equatable` | `02-two-sum.crn` and `04-bfs-grid.crn` run (`06-generics.crn` has since M3) |
| **M5. Bytes** | `Buffer<T>` and `Bytes` in linear memory, viewed from JavaScript as typed arrays without copying (decision 0003) | A program fills a `Bytes` and JavaScript reads it without a copy |

Each milestone ends with an independent review, as in Phase 1, and its programs join the test corpus (`tests/corpus/run/`).

## How it's built

- **No separate IR yet.** Decision 0013 expected one for Phase 2. M1 starts without it: code generation keeps reading the checker's types, and generic code (M2) is compiled per type by substituting type arguments into those types. If closures or pattern compilation make that awkward, an IR arrives through its own decision record.
- **Representation** follows spec chapter 7: a record or class is a GC struct, an enum is one struct per case under a base struct with a tag, `List<T>` is a struct around a GC array, a closure is a struct with a function reference and its captured values, and an interface value is the object plus a table of its methods.
- **Language questions** the phase has to settle go through decision records, starting with how values print and when `==` compares by value (M1).

## Status

| Milestone | Status |
|---|---|
| M1. Objects | Done |
| M2. Generics and interfaces | Done |
| M3. Standard library core | Done |
| M4. Closures and hashed collections | Done |
| M5. Bytes | Done |

## What M1 adds

- **Records, classes, enums and tuples** compile to Wasm GC structs (`src/codegen/objects.rs`). An enum is a base struct holding a tag, and each case with data is a subtype that adds its fields; a case without data is just the tag. All struct types share one recursive group, so a type can refer to itself, as a linked list's tail does.
- **Construction**: `Point(1, 2)` with named and default arguments, class constructors (fields start at their initialisers, then the constructor's body runs; `return;` ends it early), `Shape.Circle(1.0)` and `Shape.Empty`.
- **Members**: fields, methods (static or not, declared in the type or an `extend` block), properties, and fields used by name alone inside a method. Class fields can be assigned, including `+=` and `++`.
- **`with`**, **tuples as values** (returned, stored, passed, destructured), and **patterns** in `match`, `is` and `let`, nested to any depth: cases, record deconstruction `Point(x, 0)`, tuples, literals and guards.
- **Equality and printing** as decision 0015 says: `==` compares records, enums and tuples by value and classes by identity, and values print as the code that makes them (`Point(X: 1, Y: 2)`). A string inside a value prints as a Cairn literal, so other control characters are escaped too (`\0`, `\u{7}`). A type's own `public string ToString()` replaces the text. The compiler generates an equality or printing function only for types a program compares or prints.
- An error caused by a field's type, such as a record with a `List` field or an enum case holding one, is reported once, at that field.
- Corpus: `run/linked-list`, `records`, `classes`, `enum-match`, `tuple-values`, `shapes-interface`, `is-scope`, `member-names`, `let-patterns`, `match-tuples`, `printing`, and `valid/enum-unsupported-case`.
- **Every class field is set before it's read** (decision 0017, error C0232): a field without an initialiser must be assigned by a statement directly in the constructor's body, before any `return` and before `this` is used otherwise. Without it, a forgotten field read as a null.
- **The review** found five bugs, all fixed: names bound by `is` leaking past their condition, globals hiding a type's own properties and methods, case names in a tuple `let` (a compiler panic), an enum with an uncompilable case giving an internal error when printed, and `match (a, b)` rejecting an arm that binds the pair.

## Known gaps after M1

- **Generic types and methods** and **interface values**, including methods that come from an interface's default body, are M2.
- **Not compiled yet**: methods used as values, static properties, and fields declared inside a record's body.
- **A top-level record or class read too early**, by a function called before its `let` runs, stops the program with a null-reference panic. (Phase 1 numbers read as 0.)
- **Classes declared inside a block** (in a function or test) aren't checked at all yet, so C0232 doesn't reach them either; `cairn build` rejects them (C0301).
- **Checker gaps the review noticed**: a static method can't call a sibling static method by its name alone; tuple literals don't adapt their number types on one side of `==` (`t == (1, 2)` with a `(long, long)` t); and a field named after its type (`Point Point`) hides the type inside the record.
- Comparing or printing a very long list built from an enum recurses once per element, so tens of thousands of elements can overflow the stack.

## What M2 adds

- **Generic functions, records, enums and classes**, compiled once per set of concrete types (decision 0004): `Largest(3, 9, 4)` and `Largest("a", "b", "c")` are two functions in the module, and `Box<int>` and `Box<string>` two struct types. The checker records the type arguments it works out at each call, and code generation substitutes them into the checked types; a type's declaration is looked up already specialised (`Gen::def_of`). Generic methods on a type work too.
- **`where` bounds.** After substitution a call like `item.CompareTo(best)` is an ordinary call on a concrete type, with no indirection.
- **`CompareTo` on numbers and strings**, so `where T : Comparable<T>` works for built-in types as well as a record that declares `CompareTo`. This is the first piece of the standard library with a real signature; the rest is M3.
- **Default methods.** An interface's default body is compiled for each type that uses it, with `this` as that type. A type can override it, and defaults can call each other.
- **Interface values**: `let d: Display = Version(2, 0);`, also as parameters, results, fields and tuple parts. The value is the object and a vtable of function references (decision 0004), and a method call goes through the vtable. Records, classes and enums can all be interface values, and one can be passed to generic code (`T` is then the interface). Printing one prints the object.
- Where the checker couldn't know a type argument yet (`Push(Chain.End, 1)` types `Chain.End` before it sees the `1`), code generation takes it from the type wanted at that place.
- **Bounds are enforced** at each call (C0229): a type argument has to implement the interface its `where` clause names, with the same type arguments, and `Comparable` is met by numbers, strings and types that declare it. The wrong number of type arguments on a generic type is C0205.
- Corpus: `run/generics`, `run/interfaces`, `run/generic-bound`, `run/generic-inference`, `valid/generic-gaps`, `valid/generic-recursion`, and errors `C0229-bound-not-met` and `C0205-type-arguments`.
- **The review** found ten bugs, all fixed. The most serious: a constructor passed straight into generic code (`Unbox(Box("s"))`) lost its type argument, which also let mismatched types through `cairn check`. The others: an annotated tuple `let` of interface values, a method whose result is narrower than its interface's, two interfaces with a default of the same name, a generic function that calls itself with ever larger types (the compiler hung; it now stops with an error), explicit type arguments on method calls, and bounds that weren't checked.

## What M3 adds

- **`Option` and `Result`** are built-in enums, compiled like any other: `Some(x)`, `None`, `Ok(x)`, `Err(e)`, matching on them, printing (`Some(3)`, `Err("no")`) and `==`. `Result<void, E>` works, with `Ok(())`. `int??` reads as an Option of an Option.
- **`?`** returns early with the `None` or the `Err`; **`??`** gives a fallback, and works its right side out only when needed; **`?.`** reaches a field, property or method through an Option; **`Unwrap()`** panics on `None` or `Err`, saying which.
- **`List<T>`** is a GC struct holding a GC array and a count (`src/codegen/lists.rs`); `Add` doubles the array when it's full. List literals, `Count`, `list[i]` (read, assign, `+=`, `++`), slices, `foreach` (with patterns, `break` and `continue`), and the methods in [decision 0018](decisions/0018-standard-library-core.md). Lists work as fields of records, classes and enum cases, as globals, in generic code and holding interface values. An index out of range panics with the index and the count.
- **Strings** get `IsEmpty`, `Contains`, `StartsWith`, `EndsWith`, `IndexOf`, `Slice`, `ToUpper`, `ToLower`, `Trim` (and `TrimStart`, `TrimEnd`), `Replace`, `Repeat`, `PadLeft`, `PadRight` and `Split` (`src/codegen/strings.rs`). Each is one call to the loader, which uses the host's string functions.
- **Number formats**: `{x:F2}`, `{n:N0}`, `{n:D3}`, `{n:X}`. A format Cairn doesn't have, or one that doesn't fit the type, is error C0233.
- **Real signatures** for lists and strings (`src/check/stdlib.rs`): the checker types every member and argument, and a member that doesn't exist is error C0203 with a fix (`xs.Length` → `xs.Count`). Before M3 any member name was accepted on these types.
- **An Option or a Result has `Unwrap()` and nothing else**: `name.Length` on a `string?` is error C0203 with the fix `name?.Length`. A `let` whose value doesn't say its full type (`let xs = [];`, `let o = None;`) is error C0234, and `?` in top-level code is C0214.
- `[] == xs` and `None == x` now compile: when the left side of `==` doesn't say its type, the right side does.
- `examples/06-generics.crn` runs.
- Corpus: `run/options`, `run/options-nested`, `run/lists`, `run/lists-nested`, `run/strings`, `run/m3-review`, and errors `C0233-format`, `C0234-untyped-literal`, `C0203-list-member` and `C0203-option-member`.
- **The review** found thirteen problems; eleven are fixed. The most serious: `xs[0] = Grow(xs)` wrote to the list's old array when the right side made the list grow, so the write was lost. The index is now checked, and the array read, at the moment of the write. The others: a compiler crash on `xs[return 1] = 2`; the checker accepting any member on an Option or a Result; a `long` slice bound cut to 32 bits; `{n:F0}` and `{n:N0}` losing digits on a large `long` and switching to `1e+21` on a large `double`; `log?.Add(x)` (a method that gives nothing back) not compiling; `xs.Slice(1)`, `xs.Count = 5` and `?` in top-level code passing the checker; `bs == [6]` rejected for a `List<byte>`; a host error instead of a panic from `"a".Repeat(2147483647)`; and a spec example that used the keyword `where` as a name. The two not fixed are the first two gaps below.

## What M4 adds

- **Lambdas and function values** (`src/codegen/closures.rs`). A function value is a GC struct whose first field is a function reference, and a lambda's struct is a subtype that adds what it captured; a call passes the struct to the function, which casts it back. A top-level function's name is a value too (`xs.Where(IsEven)`), through a small wrapper. Function values can be called, stored in fields and lists, returned, and passed to generic code.
- **Captures are shared**, as [decision 0019](decisions/0019-closures.md) says: a `var` that a lambda mentions lives in a one-field box, and the function and the lambda both go through it. A `let`, a parameter or a `foreach` variable is copied, since it can't change. A lambda in a method can use `this` and the fields.
- **List methods that take a function** (`src/codegen/list_fns.rs`): `Where`, `Select`, `Any`, `All`, `Find`, `FindIndex`, `CountWhere`, `ForEach`, `Fold`, `Sum`, `Min`, `Max`, `MinBy`, `MaxBy`, and `Sort` and `SortBy` (a stable merge sort, in place). The checker works out `Select`'s result type from the lambda, and wants an order for the sorting ones (C0229).
- **`Map<K, V>` and `Set<T>`** (`src/codegen/maps.rs`): one insertion-ordered hash table, an array of entries plus an index. Literals, `map[key]` (read, assign, `+=`), `Get`, `ContainsKey`, `Remove`, `Keys`, `Values`, `Clear`, `foreach`, `==` and printing; `Add`, `Contains`, `Remove` and `ToList` on sets, and `list.ToSet()`. A key is any type compared by value, and the compiler generates its hash to match `==` ([decision 0020](decisions/0020-hashed-collections.md)); a class or a list as a key is C0229.
- **`Deque<T>`** (`src/codegen/deques.rs`): a ring in a GC array, with `PushBack`, `PushFront`, `PopFront`, `PopBack`, `PeekFront`, `PeekBack`, `ToList` and `foreach`.
- **`examples/02-two-sum.crn` and `examples/04-bfs-grid.crn` run**, which was this milestone's goal and, for two-sum, Phase 1's original one. Both are on the website's "Try it" runner.
- Corpus: `run/closures`, `run/list-functions`, `run/maps`, `run/collections-generic`, `run/two-sum`, `run/bfs-grid`, `run/m4-review`, `run/for-capture`, and the error `C0229-not-a-key`.
- **The review** ran about 250 programs, including random tests of maps, deques and sorting against Python, and found no compiler crash. It found eleven problems, all fixed but the small ones listed below. Two were captures that weren't shared: a `var` declared by a tuple pattern (`var (a, b) = (1, 2);`), and the `var` of a `for` loop written outside a block. The others: `Clear()` inside a loop over the same map still visited the cleared entries; `SortBy` called its function once per comparison, and crashed the engine if that function grew the list (it's now called once per element, and a list that changes during a sort is a panic); `NaN` left a sort half done (it now sorts last); the checker accepted `(bool b) => if (b) 1 else "s"`, indexing a set, and a list as a key through `ToSet()` or a generic function; a map literal passed straight to a generic function didn't compile; and `(string s) => Console.Print(s)` didn't either.

## What M5 adds

- **`Buffer<T>` and `Bytes`** (`src/codegen/buffers.rs`): a GC struct that says where its numbers are in the module's linear memory, how many, and of what kind. Indexing reads and writes that memory directly, with a bounds check; `Fill`, `Slice`, `CopyFrom`, `ToList`, `list.ToBuffer()`, `foreach`, `==` and printing work on it; `text.ToBytes()` and `bytes.ToText()` go between strings and UTF-8.
- **An allocator in linear memory**: blocks are powers of two (16 bytes and up), each size has a list of freed blocks, and the memory grows by as many pages as it needs when no list has one. A module that never uses a buffer has no memory at all.
- **Release** as [decision 0022](decisions/0022-buffers.md) says: the loader registers each buffer with a `FinalizationRegistry` and gives its block back when the collector drops it; `Free()` does it at once. A freed buffer has length 0, so using it is a bounds panic ("this buffer was freed"), never a read of someone else's memory.
- **Shared with JavaScript without a copy.** The loader exports `view(exports, buffer)`, a typed array on the same memory, and `newBytes(exports, length)`. `tests/host/shared-bytes.crn` and its `.mjs` are the proof: JavaScript writes a byte and Cairn's `Sum` sees it, and 2,000 buffers of 1 MB that the program never frees leave the memory far below 2 GB.
- Corpus: `run/buffers`, and the errors `C0229-buffer-element` and `C0219-slice-assign`.
- **The review** found no out-of-bounds access, use-after-free or double release inside Cairn code, including a 60,000-step random test of the allocator. Its findings were at the JavaScript boundary, all fixed: every buffer type shared one Wasm type, so JavaScript could pass a `Bytes` where a `Buffer<double>` was wanted and read past its end (each element type is now its own type, and the engine refuses the wrong one); a view whose buffer object JavaScript had dropped lost its memory to the collector (a view now keeps its buffer alive); addresses above 2 GB arrived in the loader as negative numbers; `ToText()` dropped a leading byte-order mark; `Buffer<T>(n)` and `ToBuffer()` were rejected in generic code; and `b[0..2] = x` passed the checker (it's now C0219).

That was Phase 2's last milestone. Its goal was "two-sum, BFS on a grid and a linked list run, and bytes reach JavaScript without a copy", and all four do.

## Gaps closed after M4

A pass over the lists below, before M5. Each of these was a known gap:

- **A property through an interface value** is now the object's own (it was the interface's default, a wrong answer): a property it declares, or a stored field or record component of that name. Properties have vtable slots like methods, and a type that declares neither gets the default of the interface the value is held as. A type's own property or field with a different type than the interface's is error C0229.
- **A branch or item that leaves its type open takes it from the others**: `[None, Some(1)]`, `if (c) None else Some(1)`, `if (xs.IsEmpty) [] else xs`, a `match` whose first arm is `None`, and the same for a program's own generic enums.
- **`Math`** (`PI`, `E`, `Sqrt`, `Floor`, `Ceil`, `Round`, `Pow`, `Abs`, `Min`, `Max`) and **`int.Parse`, `long.Parse`, `double.Parse`**, which return an Option ([decision 0021](decisions/0021-math-parsing-and-main.md)).
- **`Main` beside top-level `let`s** runs after them; beside other statements it isn't called, and the checker now says so (warning C0235).
- **A function that reads a top-level `let` before it has run** gets a warning (C0236). It follows names, not types, so it can miss a read through a stored function value.
- **`xs.Select(x => panic("no"))`** and a function that gives nothing back are checker errors.
- `examples/03-shapes.crn` and `examples/05-json-parser.crn` run. Every example that doesn't need `async` or the AI library now does: 01 to 06, and 11.
- **The review** of this pass found thirteen problems, eleven of them fixed. Two were compiler crashes in the new property code (two interfaces with a same-named property of different types, which was a regression, and a type whose property has a different type than its interface's). The others: a `Main` with parameters beside top-level `let`s was silently ignored (now C0302); the default of the wrong interface when two share a property name; a stored field not counting as the object's own property; a default property of a generic interface; a field named `Math`; the C0235 warning when the statements call `Main` themselves; C0236 firing on a type's own field names and missing interface defaults; a default property not usable by its bare name; and `double.Parse("1e999")` giving infinity. Left as they are: C0236 can still fire when an object is made early and its method called late, and `Fold` with a function that never returns is accepted (the start value gives the type).
- Corpus: `run/interface-properties`, `run/interface-properties-shared`, `run/inference-joins`, `run/math`, `run/parse-numbers`, `run/main-with-globals`, `run/shapes`, `run/json-parser`, the warnings `C0235-main-not-called` and `C0236-early-read`, and the errors `C0229-property-type` and `C0302-main-beside-lets`.

## Buffers after M5

The three limits M5 shipped with, closed by [decision 0023](decisions/0023-scoped-buffers.md):

- **Freed at the end of the block.** A buffer that the compiler can see never leaves its block (`syntax/walk.rs` looks at how the name is used) is freed when the block ends, with nothing written. `using let b = Bytes(n);` and `using (let b = ...) { }` do the same for a buffer that's passed around. Both free on every way out: the block's end, `return`, `break`, `continue` and `?`. A loop that makes 3,000 buffers of 1 MB now runs in 2 MB.
- **Views that stay attached.** The module's memory declares its maximum, so an engine with resizable memory gives the loader a buffer that grows in place, and `view`'s typed arrays stay good. For other engines the loader has `live(exports, buffer)`, whose `array` is rebuilt when the memory moves.
- **Exact-size large blocks.** A block over 64 KB is its size rounded to a page, and freed ones are kept in address order and joined to their neighbours. A buffer can be up to just under 4 GB.
- Corpus: `run/using-buffers`, `run/buffers-kept`, `run/buffer-allocator` (a random allocate, check and free of small and large buffers), and the error `C0237-using`.
- **The review** found the automatic free releasing buffers that were still held, by two routes, both from deciding by name: a user's own method called `ToBytes`, `ToBuffer` or `Slice` was taken for the built-in that makes a new buffer, and when two `let`s in a block shared a name, both were freed if either made a buffer. The compiler now goes by the type of what the method is called on and by the exact `let`. Also fixed: a `live` handle kept reading a freed buffer's block, and `using let b: Bytes;` with no value passed the checker. The allocator, the frees on `return`, `break`, `continue` and `?`, and the 4 GB limits held up under random tests in both memory modes.

## Known gaps after M5

- **A buffer the compiler can't see through** (passed to a function, stored, captured) without `using` waits for the collector, and a host's finalizers run only between tasks.
- **A `using` buffer that's returned or stored** is handed over freed; the checker doesn't warn.
- **Without resizable memory**, a plain `view` still goes stale when the memory grows; `live` is the answer there. And only the view itself keeps its buffer alive, not its `.buffer` or a `subarray`.
- **`null` from JavaScript** where a buffer (or any Cairn object) is wanted stops with the engine's "dereferencing a null pointer", not a Cairn message.
- **Not yet**: a view of part of a buffer without a copy, reading other number types at a byte offset, and buffers over 4 GB.

## Known gaps after M4

- **Methods as values** (`xs.Add`, `point.Distance`) and generic functions as values aren't compiled; wrap them in a lambda.
- **A function value can't be printed or compared.**
- **`Hashable` and `Equatable`** for a type's own hashing rule, and so classes as keys; set operations such as `Union`; `==` on deques.
- **A generic function called with a type that can't be a key** is caught only when the `Map` or `Set` is in its signature; inside the body it's a build error, not a check error.
- **A `test` block is checked but not run** (`cairn test` is Phase 3), so the examples' tests don't run yet.

## Known gaps after M3

- **`?` can't change the error type yet**: `Parse(x)?` in a function returning `Result<T, OtherError>` needs `From`, a static method in an interface.
- **`Assert` and the standard error types** still have loose signatures and don't compile; `Console` has only `Print` and `Write`.
- **Indexing a string** (`s[0]`), a character type, and `foreach` over a string aren't compiled. A string's `Length` and `Slice` count the host's units (decision 0018, open).
- **A slice needs its range written out** (`xs.Slice(a..b)`): a range held in a variable isn't a value yet.
- **`foreach` over `list.Indexed()`** builds the list of pairs first; looping without it is an optimisation for later.

- **Numbers, strings and lists can't be interface values**, and `extend int : Display` (or an `extend` of `string` or `List`) isn't visible to callers yet. (Since decision 0062, in Phase 4, the methods and properties of such a block are; its interfaces still aren't.)
- **Not compiled yet**: static methods of a generic type (`Box<int>.Zero()`), a generic method called through an interface value, static methods in interfaces (`From`), and `==` on interface values.
- **A vtable is built each time** an object becomes an interface value. Building each one once, as a constant, is an optimisation for later.
- **Type arguments are worked out left to right**, so some orders need help: `[] == []` and `None == None` have no type at all, and `Largest(1, 2L, 3)` types the `1` as an `int` before it sees the `long`. Writing the type (`let e: Maybe<int> = ...`) always works. `Maybe<int>.Nothing` isn't compiled yet either.
- **A type with two interfaces that both have a default method of the same name** runs the right one through an interface value, but calling it on the type itself (`Both().Hello()`) silently picks the first; the checker should call that ambiguous.
- **An error inside one copy of generic code** points at the generic declaration, not at the call that asked for that copy.
- **Standard interfaces** other than `Comparable` (`Display`, `Equatable`, `Hashable`) have no signatures yet. A program can declare its own `Display`, as `examples/06-generics.crn` does.
- **A default body in a generic interface** (`interface Scorer<T> { int Twice(T x) => ...; }`) is checked with less precise types than the rest; simple ones work, but it isn't well tested.
