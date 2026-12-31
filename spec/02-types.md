# 2. Types

Status: v0 draft.

## Built-in types

| Type | Meaning | Wasm representation |
|---|---|---|
| `bool` | `true` or `false` | `i32` |
| `byte` | 0 to 255 | `i32` |
| `int` | 32-bit signed integer | `i32` |
| `long` | 64-bit signed integer | `i64` |
| `float` | 32-bit IEEE float | `f32` |
| `double` | 64-bit IEEE float | `f64` |
| `string` | Immutable UTF-16 text (decision 0006) | JS string or GC `i16` array |
| `void` | No value | none |
| `List<T>` | Growable list | GC struct around a GC array |
| `Map<K, V>` | Hash map, insertion-ordered | GC structs |
| `Set<T>` | Hash set, insertion-ordered | GC structs |
| `Buffer<T>`, `Bytes` | Linear-memory numbers and bytes (decision 0003) | Linear memory |
| `Task<T>` | A running async computation (chapter 4) | Host promise |
| `Stream<T>` | An async sequence (chapter 4) | Host async iterator |

Integer overflow traps. `Math.WrappingAdd` and friends opt in to wrapping. Integer division by zero traps; floating-point division follows IEEE.

Numbers never convert implicitly: `int` to `long` needs `long(x)`, `double` to `int` needs `int(x)` (which truncates and traps if out of range). Literals are the exception: a number literal takes the numeric type its position expects, so `Money(1999)` works when `Money` takes a `long`, and `1` can be a `double`.

`while (true)` and `for (;;)` with no `break` never finish, so, like `return`, they have the type `never` and can end a function that returns a value.

Anything that needs a value which never arrives never finishes either: `[1, panic("x"), 3]`, `F(return)`, and every read of `a` after `let (a, b) = (panic("x"), 2);`. The parts that come first run, and nothing after them does. The compiler decides this once, after checking a file, and the code it builds follows that answer (decision 0035).

A value's type has to be fully known where the value is made. `[]` and `None` take the rest of their type from the code around them: the type written on a `let`, the other branch of an `if` or `match`, the other items of a list, a parameter, the other side of `==`, the other `return`s of a lambda. Where nothing says, that is an error (C0234) at the value, and the fix is to write the type. The same goes for a type parameter: `Try(() => panic("x"))` doesn't say what `T` is, and `Try<int>(...)` does.

## Records, classes and enums

- **Records** are immutable, compare by value, and can be copied with `with`. Use them for data, including everything a model returns.
- **Classes** have mutable fields and compare by identity. Use them for things with changing state: caches, connections, game objects. A constructor sets every field that has no initialiser before it uses the object (decision 0017).
- **Enums** are closed sets of cases, each optionally carrying data. `match` over an enum must handle every case. **An enum of the standard library's may gain a case** in any version, so a `match` on one needs an arm for what it doesn't name (`_`, or `Err(e)`), even after naming every case there is today ([decision 0110](../docs/decisions/0110-the-librarys-errors-may-grow.md)). `Option`, `Result` and `Patch` are the language's own, and never will. Another package's enum may only if it says so, with `[MayGrow]` ([chapter 6](06-modules-and-packages.md#dependencies)).
- **A record of the library's may gain a field**, always the last and optional, so what makes one still does, and JSON written before still reads. Its fields are read by name: a pattern that takes one apart by place, `Err(JsonError(path, wanted, found))`, would no longer fit, and is refused (C0327, [decision 0141](../docs/decisions/0141-what-0-2-breaks.md)). `Err(e)` and `e.Path` do. A program's own records are taken apart as ever.

All three can implement interfaces and have methods. None can inherit from another.

Any of the three can be `opaque`: outside the file that declares it, nothing such a type is made of can be used, so no other file can build one or look inside ([chapter 6](06-modules-and-packages.md#private-public-and-opaque); Phase 4).

### Equality and printing

`==` compares records, enum cases, tuples, `Option`, `Result`, `List`, `Map` and `Set` **by value**: the same type (or case) with equal fields, compared by these same rules. Classes compare **by identity**. Numbers inside compare as numbers, so `NaN` is never equal to anything (decision 0015). Functions, tasks, streams, deques, secrets and the values of an interface have no `==`, nor has what holds one (C0204). `x == None` asks only whether there is a value, so it works whatever an option holds.

A value prints as the code that would make it, with field names. Strings inside are quoted, and every control character in them is written as its escape (`\n`, `\u{1b}`), the C1 controls and U+2028 and U+2029 included, so a printed value is always one line that a terminal or a log reader takes as text ([decision 0073](../docs/decisions/0073-logging.md)); a string on its own isn't quoted, and is printed as it is. A type can declare `public string ToString()` to choose its own text, which `x.ToString()` in generic code gives as well. `private` says that it isn't meant for printing, and one that says neither is an error (C0322, decisions [0139](../docs/decisions/0139-a-tostring-that-printing-doesnt-use.md) and [0141](../docs/decisions/0141-what-0-2-breaks.md)). One that takes something, or gives anything but a `string`, is a method like any other.

```cairn
record Point(int X, int Y);
enum Shape { Circle(double R), Empty }

Console.Print(Point(1, 2));                  // Point(X: 1, Y: 2)
Console.Print(Shape.Circle(1.5));            // Circle(R: 1.5)
Console.Print($"{Shape.Empty} {(1, "a")}");  // Empty (1, "a")
Console.Print(Point(1, 2) == Point(1, 2));   // true
```

Interpolation, `ToString()` and `Console.Print` give the same text. A class prints as its type name unless it declares `ToString()`. A function and a task have no text (C0204): `$"{f}"` meant a call, and `$"{task}"` meant `await`. Where the compiler can't see that a value is one or holds one, in generic code and behind an interface, it reads `a function`, `a task` or `a stream`.

## No null: Option

`Option<T>` is either `Some(value)` or `None`. `T?` is shorthand for `Option<T>`.

<!-- unchecked: a fragment: assumes `fullName` -->
```cairn
let nickname: string? = None;
let display = nickname ?? fullName;          // default
let initial = nickname?.Slice(0..1);         // Option<string>
let name = nickname?;                        // inside a function returning Option: return None early

match nickname {
    Some(n) => Console.Print(n),
    None => Console.Print("(none)"),
}
```

Every API that can find nothing returns an Option: `List.First()`, `Map.Get(key)`, `string.IndexOf(x)`. An index that's out of range is a bug, so `list[i]` panics instead.

## Lists and strings

`List<T>` is a growable list held by reference. [Decision 0018](../docs/decisions/0018-standard-library-core.md) has the full table.

```csharp
let primes = [2, 3, 5];
primes.Add(7);                              // also InsertAt(i, x), RemoveAt(i), Clear(), Reverse()
let n = primes.Count;                       // also IsEmpty
let third = primes[2];                      // panics when out of range; primes[2] = 6 assigns
let firstTwo = primes[..2];                 // a new list; the same as primes.Slice(0..2)
let last = primes.Last() ?? 0;              // First(), Last(), RemoveLast() give an Option
let at = primes.IndexOf(5);                 // int?; Contains(5) gives a bool
foreach ((i, p) in primes.Indexed()) { }    // the position with each element

let s = "  Ada Lovelace ".Trim();           // also TrimStart(), TrimEnd(), ToUpper(), ToLower()
let size = s.Length;                        // also IsEmpty; one character is s.Slice(i..i + 1)
let parts = s.Split(" ");                   // List<string>; ["a", "b"].Join(", ") goes back
let ok = s.StartsWith("Ada");               // also EndsWith, Contains; IndexOf gives an int?
let padded = "7".PadLeft(3);                // also PadRight, Repeat(n), Replace(from, to), Slice(a..b)
let price = $"{19.989:F2} {1234567:N0} {7:D3} {255:X}";   // 19.99 1,234,567 007 FF
```

**`+` joins two strings, and only two strings** ([decision 0067](../docs/decisions/0067-ideas-from-php-and-laravel.md)). `"n = " + 5` is error C0290, with a certain fix to `$"n = {5}"`: with a number on one side the answer would hang on the order of the operators (`"x" + 1 + 2` would be `"x12"`, `1 + 2 + "x"` `"3x"`), and interpolation says where each value goes.

**A list changed inside a `foreach` over it is a warning**, C0294 ([decision 0066](../docs/decisions/0066-ideas-from-cpp.md)). The loop goes on over what is added and moves past what is removed (decision 0018), so it can skip items or never end; loop over a copy, or make the changes after the loop.

Two lists are equal when their elements are, in order, and a list prints as `[2, 3, 5]`.

**A string's characters** ([decision 0042](../docs/decisions/0042-a-character-is-a-string.md)). A string's `Length`, its indexes and its ranges count UTF-16 units on every host, as in JavaScript and C#. There is no character type: `text[i]` is a `string` holding one unit, `text[a..b]` is `text.Slice(a..b)`, and `foreach (c in text)` visits `text[0]`, `text[1]` and on. `text.Split("")` gives the same one-unit pieces. `text.Get(i)` is the question beside the brackets, a `string?`. `text.CodeAt(i)` is that unit as an `int` from 0 to 65,535, and `string.FromCode(n)` goes back (a `string?`, `None` past 65,535). `text.Runes()` is the whole characters, each one or two units (an emoji is two). A string can't be changed: `text[i] = "x"` is an error.

<!-- unchecked: a fragment: expressions shown with their values, not statements -->
```cairn
let text = "a(b)😀";
text[1] == "("              // true: two numbers compared, no string made
text.Get(99)                // None
text.Runes().Count          // 5; text.Length is 6
foreach (c in text) { ... } // six one-unit strings, with no list made first
```

**Half a character is still a string.** `text[4]` above is half of the emoji's pair. It compares and hashes by its units like any string, can be written as `"\u{d83d}"`, and prints inside a value as that escape. Where text leaves for something that wants UTF-8 (the terminal, `ToBytes()`), a half on its own becomes U+FFFD. A top-level `let` can't hold a literal with a half in it yet: the half is put together when the program runs, so the `let` isn't a constant (C0241).

Lists also have the methods that take a function ([decision 0019](../docs/decisions/0019-closures.md)):

```csharp
let adults = people.Where(p => p.Age >= 18).Select(p => p.Name);
let oldest = people.MaxBy(p => p.Age);          // Person?; also MinBy, Find, FindIndex
let total = prices.Fold(0.0, (sum, p) => sum + p);   // or prices.Sum()
if (people.Any(p => p.Age > 100)) { }           // also All, CountWhere, ForEach
people.SortBy(p => p.Name);                     // in place and stable; Sort() orders by the values
```

**What sorts** ([decision 0050](../docs/decisions/0050-values-that-sort.md)). Numbers, strings and `bool` (`false` first); tuples, records and enums whose fields all sort, `Option` and `Result` among them; and any type that declares `CompareTo`, which is then its order. A tuple or a record compares its first field, then on a tie the next, in the order they are declared. An enum compares by case first, in the order the cases are declared, so a sorted list of `int?` ends with its `None`s; two values of one case go by their fields. In a sort, in `Min` and `Max`, and inside a tuple, record or enum, a NaN counts as the largest number and equal to itself; between two numbers on their own, `<` is the machine's, where a NaN is neither smaller nor larger than anything. A class, a list, a map and a function have no order unless they declare `CompareTo`.

<!-- unchecked: a fragment: assumes `picks` -->
```cairn
record Pick(double Score, string Title);
picks.Sort();                     // by Score, then Title
let best = picks.Max();           // Pick?
(2, "b") < (2, "c")               // true: `<` works on any type that sorts
Pick(1.0, "x").CompareTo(Pick(1.0, "w"))   // positive
```

Moving a record's fields changes how it sorts; it changes the printed interface too (chapter 6), so the change shows where it is reviewed.

`Math` has `PI`, `E`, `Sqrt`, `Floor`, `Ceil`, `Round`, `Pow`, `Log`, `Exp`, `Abs`, `Min` and `Max`. `int.Parse(text)`, `long.Parse(text)` and `double.Parse(text)` return an Option, `None` when the text isn't a number of that type ([decision 0021](../docs/decisions/0021-math-parsing-and-main.md)).

## Maps, sets and deques

`Map<K, V>` and `Set<T>` remember the order things were added. A key is any type compared by value: a number, a string, a tuple, a record or an enum, but not a class, a list or a function ([decision 0020](../docs/decisions/0020-hashed-collections.md)).

```csharp
let ages = ["ada": 36, "alan": 41];             // Map<string, int>; [:] is an empty one
ages["grace"] = 85;                             // add or replace
let a = ages["ada"];                            // panics when the key is missing
let b = ages.Get("bob") ?? 0;                   // Get gives an Option
foreach ((name, age) in ages) { }               // in the order they were added
ages.Remove("alan");                            // also ContainsKey, Count, Keys, Values, Clear()

let seen = Set<Cell>();                         // or cells.ToSet()
if (seen.Add(cell)) { }                         // true the first time; also Contains, Remove
let queue = Deque<Job>();                       // PushBack, PushFront, PopFront, PopBack, PeekFront
while (queue.PopFront() is Some(job)) { }
```

## Bytes and buffers

`Bytes` and `Buffer<T>` hold numbers in linear memory instead of in garbage-collected objects, so the host can read and write them in place: as a JavaScript typed array, a WebGPU buffer, or the input of a Rust library ([decision 0022](../docs/decisions/0022-buffers.md)). `T` is `byte`, `int`, `long`, `float` or `double`, and `Bytes` is `Buffer<byte>`.

```csharp
let pixels = Bytes(640 * 480 * 4);          // that many zero bytes; the length is fixed
pixels[0] = 255;                            // panics when out of range
let samples = Buffer<double>(1024);
samples.Fill(0.5);                          // also CopyFrom(other), Slice(a..b), ToList()
let utf8 = "héllo".ToBytes();               // 6 bytes
let text = utf8.ToText() ?? "(not text)";   // string?: None if the bytes aren't UTF-8
samples.Free();                             // optional: give the memory back now
```

A buffer's memory is given back when its block ends, if the compiler can see the buffer never leaves the block; otherwise when the collector drops it, or at once by `Free()`. One made in the middle of an expression and only read there is given back as soon as it has been read (`bytes[2..6].ToText()`, `text.ToBytes()[0]`, `foreach (b in text.ToBytes())`), and `text.ToBytes().Count`, the length of a text in UTF-8, makes no buffer at all. `using` says a buffer ends with its block even though it's passed around ([decision 0023](../docs/decisions/0023-scoped-buffers.md)):

```csharp
using let frame = Bytes(width * height * 4);   // freed at the end of this block, or by
Render(frame);                                  // return, break, continue or `?` out of it
```

A freed buffer is empty, and indexing it panics. So a `using` buffer that leaves its block (returned, yielded, assigned, added to a collection, wrapped in `Some`, `Ok` or `Err`, or the block's own value) is warned about (C0303), with a fix that drops `using`; passing it to a function that reads it is not.

## Errors: Result

`Result<T, E>` is either `Ok(value)` or `Err(error)`. Errors are ordinary values, usually an enum:

```cairn
enum ParseError {
    UnexpectedEnd,
    UnexpectedChar(string Char, int Offset),
}

Result<int, ParseError> ParseDigit(string s, int offset) {
    if (offset >= s.Length) return Err(ParseError.UnexpectedEnd);
    ...
}
```

**`?` propagates:** in a function returning `Result<T, E>`, `expr?` unwraps an `Ok` or returns the `Err`. The error types must match, or the function's error type must say how it is made from the other, with a static `From`:

```cairn
enum ParseError { Bad(string Text) }
enum AppError { BadInput(string Why) }

extend AppError : From<ParseError> {
    public static AppError From(ParseError e) => AppError.BadInput(e.ToString());
}

Result<int, ParseError> Parse(string s) => if (s == "1") Ok(1) else Err(ParseError.Bad(s));

Result<int, AppError> Next(string s) {
    let n = Parse(s)?;      // an `Err(ParseError)` leaves as `Err(AppError.From(it))`
    return Ok(n + 1);
}
```

**In the entry file's statements, `?` ends the program** ([decision 0094](../docs/decisions/0094-question-mark-ends-the-program.md)): there is no function to return from, so an `Err` or a `None` stops the program there, and the host says so as an error, not a panic: `error: a \`?\` ended the program:`, the value as `Console.Print` prints it, and the line of the `?`, with exit code 1. Any error type will do, since nothing is converted. A test file's top-level code and a namespace's don't run as a program, so `?` there is C0214; in a function or lambda written at the top level, it returns from that function.

```cairn
Result<int, string> Port(string text) => match int.Parse(text) {
    Some(n) => Ok(n),
    None => Err($"not a port: {text}"),
};

let port = Port("80x")?;    // an `Err` ends the program here, with its value and this line
Console.Print(port);
```

The `?` calls `From` on the way out, so what `From` uses is asked of the function the `?` is in. The conversion is a `public static` method named `From` that takes exactly the one type and gives the other, with a body, not `async` and not generic. A type has one `From` today, so it converts from one other type; a second error type is converted where it arises, `Parse(s).MapErr(e => ...)?`. Anything else is C0214, which says which of the two to write.

**In a lambda, `?` leaves the lambda**, never what is around it, so the lambda has to give an `Option` or a `Result` of its own: `xs.Select(x => Some(x? + 1))`. What it fails with comes from its body, or from what is around it. When only what is around it says, a `From` that uses something is refused (C0214), since the lambda has been handed on by then as one that doesn't: convert the error in the lambda, with `.MapErr(...)`.

**A `Result` can't be dropped by accident.** A statement whose value is a `Result`, such as `Save(note);`, gets a warning: the error in it would be lost. So does a `Result` in a branch or a loop's body that nothing reads, as in `if (changed) Save(note);`, or at the end of a `void` function or lambda. Pass it on with `?`, deal with it with `match` or `is Err(e)`, or write `let _ = Save(note);` to drop it on purpose ([decision 0037](../docs/decisions/0037-an-ignored-result-is-a-warning.md)). An `Option` left unused gets no warning: dropping one, as `list.RemoveLast();` does, is ordinary.

**A value thrown away from something that changes nothing is a warning**, C0293 ([decision 0066](../docs/decisions/0066-ideas-from-cpp.md)): a statement that is only a call to a member of `string`, one of `List`'s members that give a new value (`Where`, `Select`, `Slice` and the like), `Map`, `AndThen`, `OrElse` or `MapErr`, or a `with`. Strings never change, so `name.Trim();` does nothing. `[MustUse("why")]` on a type, or a function outside any type, asks the same of a program's own, with its reason in the warning, and `await Send();` throws away what `Send` gives as `Send();` does. `let _ = ...;` drops a value on purpose and says nothing.

`MapErr` changes a `Result`'s error and leaves a value as it is: `Lookup(key).MapErr(k => AppError.NotFound(k))?`.

**Bugs trap instead:** indexing out of range, integer overflow, `panic("...")` and `Unwrap()` on `None` or `Err` stop the program with a stack trace. They are not catchable. A host can restart a crashed worker; the program itself can't recover.

### How a library function fails

The standard library keeps to one rule ([decision 0041](../docs/decisions/0041-questions-and-promises.md)), so that a name says how a function fails.

**A question returns an `Option` or a `Result`, and never panics**: `First`, `Last`, `Find`, `IndexOf`, `Get`, `Parse`, `MaxBy`, `RemoveLast`.

**A promise panics when it's broken.** Four kinds are written by the programmer:

| Promise | Written as |
|---|---|
| A position that exists | `x[i]`, `x[a..b]`, a name ending in `At` (`RemoveAt`), `Slice`, and `Task.Race` of a list, which needs a first |
| Arithmetic that fits | `+` `-` `*` `/` `%` on whole numbers, a conversion such as `int(x)`, and the library's sums (`Sum`, `Math.Abs`) |
| A value that is there | `Unwrap()` |
| Saying so | `Assert`, `panic`, `todo` |

A fifth belongs to no line: running out of stack or memory. How deep calls can go is the host's: a simple function called itself 10,000 times in Node and in Firefox, and between 5,000 and 6,000 in a worker in Chrome, so a long walk that must run in a page is a loop. Nothing else in the library panics. A negative count is none (`"ab".Repeat(-1)` is `""`), and an argument with no harmless answer makes the function a question.

`x[k]` promises; `x.Get(k)` asks. A panic with a reason is `value ?? panic("why it must be there")`.

`Get` is on a list, a string, a map, `Bytes` and a `Buffer`. A sort whose key function changes the list sorts what the list held when it began. A buffer's `CopyFrom` copies as much as fits and returns how many elements that was.

## Pattern matching

<!-- unchecked: a fragment: assumes `value` -->
```cairn
let description = match value {
    Json.Null => "null",
    Json.Bool(true) => "yes",
    Json.Bool(false) => "no",
    Json.Number(n) when n < 0 => "negative",
    Json.Number(_) => "a number",
    Json.Text(s) => $"text of length {s.Length}",
    Json.Array(items) => $"{items.Count} items",
    Json.Object(_) => "an object",
};
```

- Inside `match`, case names can be written without the enum name when the scrutinee's type is known: `Number(n)` instead of `Json.Number(n)`.
- Patterns: `_`, literals, bindings, enum cases with sub-patterns, tuples `(a, b)`, record deconstruction `Point(x, 0.0)`, and lists.
- **List patterns** (decision 0056) test a list's shape: `[]` is empty, `[a, b]` has exactly two items, `[first, ..]` at least one, `[.., last]` at least one counted from the end, `[first, .., last]` at least two. Each item is a pattern. `..` stands for any number of items, at most once (C0124), and binds nothing (C0125): the rest is a slice, `xs[1..]`, where the copy it makes can be seen.

```cairn
int Sum(List<int> xs) => match xs {
    [] => 0,
    [first, ..] => first + Sum(xs[1..]),
};
```

- `when` adds a guard.
- A missing case is a compile error that names every missing case and can insert them (Phase 1 diagnostics).

## Generics

```cairn
public class Stack<T> {
    List<T> items = [];
    public void Push(T item) { items.Add(item); }
    public T? Pop() => items.RemoveLast();
    public int Count => items.Count;
}

public T Max<T>(List<T> items) where T : Comparable<T> { ... }
```

- Generics are compiled once per concrete type (decision 0004).
- Bounds use `where T : Interface`. Several bounds: `where T : Comparable<T>, INamed`. A method of a generic type can say what it needs of the type's own `T`; a property and a constructor can't. A `where` for a name that is no type parameter there, or the same bound twice, asks for nothing and is refused (C0229, [decision 0141](../docs/decisions/0141-what-0-2-breaks.md)), and a type parameter is declared once (C0211).
- **Generic code says what it needs of `T`, and each call is held to it** (error C0229, [decision 0141](../docs/decisions/0141-what-0-2-breaks.md)). Two bounds are not interfaces but what a type is by what it is made of, so no type claims them:
  - `Equatable`: values of it can be compared with `==`, which `Assert.Equal` and a list's `Contains` and `IndexOf` do too.
  - `Hashable`: it can be a key, an item of a `Set`, or what `Distinct` compares ([maps, sets and deques](#maps-sets-and-deques)). A key can be compared, so `Hashable` is `Equatable` as well.

  Where a signature has a `Map<K, V>` or a `Set<K>` in it, or a type has a field of one, `K` is `Hashable` without a word. A generic function that calls another passes on what that one needs, `Comparable<T>` and the program's own interfaces included. `cairn fix` writes a bound that is missing.
- No variance annotations in v0. `List<Cat>` is not a `List<Animal>`.
- No mutable statics in generic items (decision 0004).

```cairn
int? Place<T>(List<T> items, T wanted) where T : Equatable => items.IndexOf(wanted);
int Kinds<T>(List<T> items) where T : Hashable => items.Distinct().Count;

Map<K, int> Tally<K>(List<K> items) {   // the `Map<K, int>` says that `K` is a key
    let seen: Map<K, int> = [:];
    foreach (item in items) { seen[item] = (seen.Get(item) ?? 0) + 1; }
    return seen;
}
```

## Interfaces

Interfaces have Rust trait semantics with C# syntax.

```cairn
public interface INamed {
    string Name();
}
```

- A type implements an interface on its declaration (`record City(...) : INamed`) or in an `extend` block in the same package as the type or the interface (C0328).
- Interfaces can have default method bodies.
- **What two interfaces both give, the type writes** ([decision 0142](../docs/decisions/0142-a-method-two-interfaces-write.md)). Where two interfaces of a type give a method or a property of the same name a body, the type has one of its own, which both then use (C0229). A generic interface with two different arguments is two. A `static` method isn't given to the type.
- **A method that implements an interface's method names its parameters as the interface does** ([decision 0067](../docs/decisions/0067-ideas-from-php-and-laravel.md)). A call may name its arguments, so a method that swapped them would make one call mean two things: error C0291, whose certain fix renames each parameter and every use of it, named arguments included. An editor's rename renames them together.
- An interface used as a type (`let place: INamed = city;`) is a value that carries its implementation. Generic code with a bound (`where T : INamed`) is compiled per type instead and has no indirection. A parameter that the interface gives a default may be left out there, also where the type's own method gives it none.
- **A default is the interface's** ([decision 0141](../docs/decisions/0141-what-0-2-breaks.md)). Where a method and the interface's both give a parameter a default, it is the same literal or the same constant, or a call that leaves it out would mean one thing on the type and another through the interface (C0229). A method may give none, and one may give a default where the interface has none. Two interfaces of one type give a parameter of the same method the same default, if they both give one.

A method may not ask more of `T` in its `where` than the interface's does: whoever calls through the interface was asked only for that (C0229).

**A type is held to what it says it implements** ([decision 0141](../docs/decisions/0141-what-0-2-breaks.md)). What it names is an interface, once, and it has every method that the interface gives no body (C0229): there is no inheritance, so `class Dog : Animal` says nothing where `Animal` is a class, and one of the language's own types (`extend string : INamed`) can't say anything. Two interfaces are the language's, because something calls them:

| Interface | Needs | Called by |
|---|---|---|
| `Comparable<T>` | `public int CompareTo(T other)` | `<`, `Sort`, `Max` and the rest of what puts values in order, where `T` is the type itself, and generic code with that bound. A record or an enum without a `CompareTo` goes in order by its parts and doesn't say so. One that is `private` isn't meant for an order, and then the type has none; one that says neither is C0322 |
| `From<E>` | `public static T From(E e)` in a type `T` without type parameters | `?`, which turns an `E` into a `T` ([Errors](#errors-result)). A type has one, and it is no bound: nothing in generic code can call it |

Nothing asks a type for an `Equals` or a `GetHashCode` as C# does: values have neither, and `==`, a `Map` and a `Set` go by what a value is made of. So a type that declares `Equals` of its own type, or `GetHashCode()`, is refused (C0325) unless it is `private`; a comparison of one's own has a name that says what it compares.

## Type inference

Local bindings, lambda parameters and generic arguments are inferred. Function signatures, record fields and public declarations are always written out. That keeps signatures readable for people and for coding agents, and makes errors local.
