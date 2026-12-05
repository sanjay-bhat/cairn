# Error codes

Every diagnostic has a stable code. A code never changes meaning; retired codes are not reused. `cairn check --format json` returns the code, the severity, the span and any machine-applicable fixes. Errors make `cairn check` fail; warnings don't.

The Spec column names the section of the specification each rule comes from; `cairn mcp`'s `explain` and `manager` tools quote it to a coding agent (decision 0038). A dash marks a limit of the compiler, or the compiler's own fault, which no rule of the language covers. A new code needs its section here, as well as its row and its program in `tests/corpus/errors`.

## Syntax (C01xx)

| Code | Meaning | Fix offered | Spec |
|---|---|---|---|
| C0101 | Unexpected character | `&` → `&&`, `\|` → `\|\|` | [Operators, highest precedence first](../spec/01-syntax.md#operators-highest-precedence-first) |
| C0102 | String never closed | Close it at the end of the line | [Lexical structure](../spec/01-syntax.md#lexical-structure) |
| C0103 | Invalid number | | [Lexical structure](../spec/01-syntax.md#lexical-structure) |
| C0104 | Block comment never closed | | [Lexical structure](../spec/01-syntax.md#lexical-structure) |
| C0105 | Unknown escape in a string | | [Lexical structure](../spec/01-syntax.md#lexical-structure) |
| C0106 | Interpolation `{` never closed | | [Lexical structure](../spec/01-syntax.md#lexical-structure) |
| C0110 | Expected something else here | Insert a missing `;`, `)` or `,` | [Grammar sketch](../spec/01-syntax.md#grammar-sketch) |
| C0111 | Reserved word used as a name, or a function or type called `Some`, `None`, `Ok`, `Err` or `panic`, which are the language's own | | [Lexical structure](../spec/01-syntax.md#lexical-structure) |
| C0112 | `new` (Cairn has none) | Remove it | [Differences from C#](../spec/01-syntax.md#differences-from-c) |
| C0113 | `null` (Cairn has none) | Use `None` | [No null: Option](../spec/02-types.md#no-null-option) |
| C0114 | `var`/`let` in a `foreach` binding | Remove it | [Differences from C#](../spec/01-syntax.md#differences-from-c) |
| C0115 | Interpolated string used as a pattern | | [Pattern matching](../spec/02-types.md#pattern-matching) |
| C0116 | Nested too deeply (the parser allows 1024 levels, and a bracket or block can take more than one, so about 500 brackets inside each other is the most), or a chain of more than 10,000 operators or `.member`s, or a type ending in more than 8 `?`, or a piece of text in a string longer than 64 KB, or a file built to make the parser read the same text over and over | | — |
| C0117 | A C# cast, `(long)x`: Cairn has none. A number is converted by calling its type, `long(x)`, and read from text with `int.Parse(s)`; text comes from `ToString()`, a `bool` from a comparison, and for any other type a pattern (`is`, `match`) asks what a value is | `(long)x` → `long(x)`, unless what follows is text | [Built-in types](../spec/02-types.md#built-in-types) |
| C0118 | An expression too deeply nested to type-check, or one whose type has more than 1,000 parts (`(a, a)` doubles a type; give the repeated part a name), or a file whose large types come to more than 1,000,000 parts between them, or a `match` with too many combinations of cases to check | | — |
| C0119 | A source file of more than 2 MB | | — |
| C0120 | More than 200 errors and warnings in one file: the rest are counted, not listed | | — |
| C0121 | `pair.0`, a tuple's part by number: Cairn has no `.0`. Take the tuple apart: `let (a, b) = pair;`, or `(a, b)` in a `match` arm or a `foreach` | | [Statements](../spec/01-syntax.md#statements) |

## Names and types (C02xx)

| Code | Meaning | Fix offered | Spec |
|---|---|---|---|
| C0201 | Unknown type | The closest type name | [Built-in types](../spec/02-types.md#built-in-types) |
| C0202 | Unknown name | The closest name in scope | [Declarations](../spec/01-syntax.md#declarations) |
| C0203 | No such member, case or static method. That includes members of `List` and `string` (decision 0018), and any member but `Unwrap()` on an Option or a Result. Also any member of a type that has none (a number, a `bool`, a function, a tuple), an unknown member of `Console`, and a member of one of the language's own types that it doesn't have (`Bytes.Print`, `bool.Parse`) | The closest member; `?.` on an Option | [Lists and strings](../spec/02-types.md#lists-and-strings) |
| C0204 | Type mismatch. Also a value where none fits: a `void` parameter, a list or a map of `void`, `()` passed to a generic function, a default value of the wrong type (on a parameter, a record's field or an enum case's), indexing something with no positions (`n[0]`, a record), printing a function or putting one in a string | Wrap in `Some(...)` when an optional is expected; add `()` to a method named without its call (`shape.Label` → `shape.Label()`); convert the narrower of two number types (`big < long(limit)`) | [Built-in types](../spec/02-types.md#built-in-types) |
| C0205 | Wrong number of arguments, fields or pattern parts, including `int(...)` with other than one number. Also the wrong number of type arguments for one of the language's own types (`List` alone, `Map<int>`), and type arguments on something that takes none | Add `(_)` to a case that carries data | [Expressions](../spec/01-syntax.md#expressions) |
| C0206 | Unknown or repeated named argument | The closest parameter name | [Declarations](../spec/01-syntax.md#declarations) |
| C0207 | Calling something that can't be called, such as `string(x)`. Also a module, a type, or a name that has to be called, used where a value goes: `let c = Console;`, `Console("a")`, `F(double)`, `Console.Print` with no call, a bare `Some`, `panic.Print(x)` | Remove `()` from a case without data | [Expressions](../spec/01-syntax.md#expressions) |
| C0209 | `match` doesn't handle every case | Insert the missing cases (a catch-all `_` when more than 12 are missing) | [Pattern matching](../spec/02-types.md#pattern-matching) |
| C0210 | Assigning to a `let` binding | Declare it with `var` | [Statements](../spec/01-syntax.md#statements) |
| C0211 | Declared twice, including a second constructor, and two members of one type with the same name, whatever their kinds (a field and a method, two properties) | | [Declarations](../spec/01-syntax.md#declarations) |
| C0212 | Assignment or `++`/`--` used as a value | | [Operators, highest precedence first](../spec/01-syntax.md#operators-highest-precedence-first) |
| C0213 | `return` with a missing or unwanted value (top-level code returns nothing), or a function or block lambda that can reach its end without returning | | [Statements](../spec/01-syntax.md#statements) |
| C0214 | `?` on something that isn't an Option or Result, in a function that can't return it, or in top-level code | | [Errors: Result](../spec/02-types.md#errors-result) |
| C0216 | `await` on something that isn't async | | [async and await](../spec/04-async.md#async-and-await) |
| C0217 | Async call used without `await` | Add `await` | [async and await](../spec/04-async.md#async-and-await) |
| C0219 | Assigning to a record field or read-only field, or to a slice (`xs[0..2] = ...`). Also the left of `=` not being somewhere a value can go (`1 += x`, `F() = 2`), and assigning to part of a string or a set | | [Records, classes and enums](../spec/02-types.md#records-classes-and-enums) |
| C0220 | Constructor not named after its class | Rename it | [Declarations](../spec/01-syntax.md#declarations) |
| C0221 | `this` outside a method | | [Declarations](../spec/01-syntax.md#declarations) |
| C0222 | `?.` or `??` on a value that's never `None` | Use `.`; remove the `?? ...` | [No null: Option](../spec/02-types.md#no-null-option) |
| C0223 | `foreach` over something that isn't a collection: a number, a tuple, an Option or a Result, or a call that returns nothing (`xs.Sort()`) | | [Statements](../spec/01-syntax.md#statements) |
| C0224 | `with` on something that isn't a record | | [Records, classes and enums](../spec/02-types.md#records-classes-and-enums) |
| C0225 | Static method called on a value, or instance method on the type | | [Declarations](../spec/01-syntax.md#declarations) |
| C0226 | A `let`, `foreach` or `eval` pattern that doesn't match every value | | [Pattern matching](../spec/02-types.md#pattern-matching) |
| C0227 | A number literal that doesn't fit its type, including a floating-point literal too large for it | Add `L` to make it a `long` | [Built-in types](../spec/02-types.md#built-in-types) |
| C0228 | **Warning:** a `match` arm that can never match | | [Pattern matching](../spec/02-types.md#pattern-matching) |
| C0229 | A type that implements an interface but lacks one of its methods or has one with a different signature; a generic argument that doesn't implement its `where` bound; a `Map` key or `Set` element that isn't compared by value (a class, a list, a function: decision 0020); `Sort`, `Min`, `Max` and the `By` methods on values with no order (decision 0019); or a `Buffer` of something that isn't a number (decision 0022) | | [Interfaces](../spec/02-types.md#interfaces) |
| C0230 | `break` or `continue` outside a loop, or in a loop's condition, step or range (even inside another loop), or in a lambda | | [Statements](../spec/01-syntax.md#statements) |
| C0231 | **Warning:** code not written yet: a `todo()` or `todo("why")`. It fits anywhere and says what would fit there: the type it needs, the names in scope that have it, what is one step from them (`item.Price`, `Some(item)`) and the functions that return it; in JSON these are the `hole` field. The program builds, and stops with `panic: not written yet` if it reaches the hole (decisions 0016 and 0031) | | [For coding agents](../spec/05-ai.md#for-coding-agents) |
| C0232 | A field that may be read before it's set: a class field with no initialiser and no direct assignment in the constructor's body; `this` used (a method, a property, a field not yet set, or `this` itself) or a `return` before every field is set; an initialiser that reads a later field, a method or `this`; a `static` field; or a field without an initialiser in a record or enum (decision 0017) | | [Declarations](../spec/01-syntax.md#declarations) |
| C0233 | A format in a string that Cairn doesn't have (`{x:Q2}`), or that doesn't fit the value: only `F`, `N`, `D` and `X`, and `D` and `X` only on whole numbers (decision 0018) | | [Lists and strings](../spec/02-types.md#lists-and-strings) |
| C0234 | A `let` with no type and no value (`let total;`), or one with no written type whose value doesn't say its full type: `let xs = [];`, `let m = [:];`, `let o = None;`, `let r = Ok(1);`, or a lambda with no parameter types (`let f = x => x + 1;`). Also a `todo()` where something else has to know its type: on a top-level `let`, a pattern or a loop's variable with no type, or as the whole result of a lambda (decision 0031). Also any value used where its whole type has to be known while part of it is open: printed, looped over, indexed, asked for a member, put before `?`, or left as a statement (`Console.Print([])`, `None.Name`, `Err("x");`) | Also any other value whose type is still part open where it is made, once a file has no other errors: an arm of a `match` used as a statement (`false => [],`), a tuple holding a lambda with no parameter types (decision 0035). And a call whose type parameter would be `never`, because the only thing that says it is a function that never returns: write it, as in `Try<int>(...)`. | [Built-in types](../spec/02-types.md#built-in-types) |
| C0235 | **Warning:** a `Main` function that never runs, because the file has top-level statements other than `let`s (decision 0021) | | [Source files](../spec/01-syntax.md#source-files) |
| C0236 | **Warning:** a top-level statement calls a function that reads a top-level `let` further down, which hasn't run yet (decision 0021) | | [Source files](../spec/01-syntax.md#source-files) |
| C0237 | `using` on something that isn't a `Bytes` or `Buffer`, on a pattern, or on a top-level `let` (decision 0023) | | [Bytes and buffers](../spec/02-types.md#bytes-and-buffers) |
| C0238 | **Warning:** a `Result` used as a statement, so the error in it is lost: `Save(note);`. Pass it on with `?` (offered as the fix in a function that returns a `Result` with the same error type), deal with it with `match` or `is Err(e)`, or drop it on purpose with `let _ = ...;`. An unused `Option` gets no warning (decision 0037) | `?`, where it compiles | [Errors: Result](../spec/02-types.md#errors-result) |
| C0239 | A name that two namespaces a file opens with `using` both have: the short name could mean either, so neither is chosen (decision 0039). Write the full name, as in `Shop.Orders.Line` | Write either full name | [Projects and namespaces](../spec/06-modules-and-packages.md#projects-and-namespaces) |
| C0240 | A `using` of a namespace the project doesn't have. A namespace is its folder's path under `src/`, each part in `PascalCase`, after the project's root namespace (decision 0039). Namespaces under `Std` aren't checked yet | | [Projects and namespaces](../spec/06-modules-and-packages.md#projects-and-namespaces) |
| C0241 | Code at the top level of a project's file that isn't the entry file (decision 0039). Only `src/main.crn` runs; in any other file under `src/` a top-level `let` of one name is a constant, which the compiler works out, and anything else is this error: a `var`, a `let` of a pattern or with no value, a statement, a constant that isn't a number, a string or a `bool`, or one whose value calls a function or holds anything but literals, other constants, operators and number conversions. A `double` or `float` joined to a string, or a format in one, is turned into text when the program runs, so it is here too. In a file under `tests/`, `let`s and `var`s are made afresh for each test, and any other statement is this error | | [Projects and namespaces](../spec/06-modules-and-packages.md#projects-and-namespaces) |
| C0242 | A constant whose type isn't written, where it has to be: its value isn't a single literal (a number, a string, `true` or `false`), or it is `public`, which always says its type (decision 0039) | `: int` (the literal's type), for a `public` one | [Projects and namespaces](../spec/06-modules-and-packages.md#projects-and-namespaces) |
| C0243 | A constant that needs its own value to be worked out, however far round, across files too. The note names the way round: `` `Soft` needs `Hard`, `Hard` needs `Soft` `` (decision 0039) | | [Projects and namespaces](../spec/06-modules-and-packages.md#projects-and-namespaces) |
| C0244 | A constant whose arithmetic doesn't fit its type (`Day * 1000000` as an `int`, `byte(300)`, a `double` too large for `long(...)`), or divides by zero. When run it would stop the program; the compiler works a constant out, so it is an error when compiled (decision 0039) | | [Projects and namespaces](../spec/06-modules-and-packages.md#projects-and-namespaces) |
| C0245 | A name that the entry file (`src/main.crn`) declares, used from another file. The entry file is the top of the program: it sees its namespace, and no other file sees it, neither its functions nor its types (decision 0039). What other files need belongs in another file | | [Projects and namespaces](../spec/06-modules-and-packages.md#projects-and-namespaces) |
| C0246 | A declaration or a member written `private`, used from another file than the one it is written in. `private` is the file's own; an `extend` block in another file is another file (decision 0039). Without the word, the whole package can use it | | [`private`, `public` and `opaque`](../spec/06-modules-and-packages.md#private-public-and-opaque) |
| C0250 | Warning: a file's own declaration (a `private` one, or one in a file under `tests/`) has the name of one its namespace offers from another file. The file's own is the one its code means, which is easy to miss in a test written to test the other (decision 0039) | | [`private`, `public` and `opaque`](../spec/06-modules-and-packages.md#private-public-and-opaque) |

## Code generation (C03xx)

Reported by `cairn build` and `cairn run`, after checking succeeds.

| Code | Meaning | Fix offered | Spec |
|---|---|---|---|
| C0301 | Code that `cairn check` accepts but `cairn build` can't compile yet, such as indexing a string or an `async` method. The message names the phase that brings it, when one has it on its list | | — |
| C0302 | A `Main` function with parameters, or that returns something other than `void` or `int` | | [Source files](../spec/01-syntax.md#source-files) |
| C0399 | Internal compiler error: the compiler produced invalid WebAssembly or skipped a function it should have compiled, or `cairn fmt` would have changed a file's code (it leaves the file as it was). Please report it | | — |
