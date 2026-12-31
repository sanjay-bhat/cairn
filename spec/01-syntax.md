# 1. Syntax

Status: v0 draft. `cairn check` checks everything in this chapter, and `cairn build` builds most of it. What can't be built yet, `cairn check` says so of (C0301), naming the phase that brings it when one has it on its list ([decision 0106](../docs/decisions/0106-no-errors-means-it-builds.md)).

Cairn reads like C#. Where it differs, the difference is listed under [Differences from C#](#differences-from-c).

## Source files

- Files use the `.crn` extension (decision 0009) and are UTF-8.
- A file on its own is a whole program. A folder with a `cairn.toml` is a project of many files, where each folder is a namespace ([chapter 6](06-modules-and-packages.md); projects arrive in Phase 4).
- The entry file of a program may contain top-level statements, as in C# 9. A project's other files contain only declarations and constants (a `let` the compiler works out: a literal, or operators on literals and other constants). In the entry file, a top-level `let` or `var` is a global. Its name is declared once, and no function or type of the file has it (C0211). It has its value from its statement on: a statement that calls a function which reads it before then is an error (C0236), and one handed on and called too early panics with the name ([decision 0141](../docs/decisions/0141-what-0-2-breaks.md)). If the file also has a `Main` and its statements are all `let`s, they run first and then `Main` does; with other statements, those are the program and `Main` isn't called ([decision 0021](../docs/decisions/0021-math-parsing-and-main.md)). A `Main` that runs returns `void` or `int`, its exit code, and takes nothing, or a `List<string>`: what the program was handed.
- **What a program is handed is `args`**, a `List<string>` of what follows `--` ([decision 0132](../docs/decisions/0132-files-arguments-and-input.md)): after `cairn run count.crn -- a.txt b.txt` it is `["a.txt", "b.txt"]`, and an empty list where nothing follows. It is as if the entry file began with `let args: List<string> = ...;`: its statements, functions and tests see it, another file doesn't (C0202), and it can't be assigned (C0210). A program that declares an `args` has its own, wherever that is in scope.

## Lexical structure

```cairn
// line comment
/* block comment */
/// Doc comment. Attached to the next declaration, shown on hover,
/// and used as the description in generated JSON schemas.
```

**Identifiers** are letters, digits and `_`, not starting with a digit. Types, functions, properties and enum cases are `PascalCase`; locals and parameters are `camelCase`. The compiler doesn't reject the wrong case; a warning for it is planned ([decision 0025](../docs/decisions/0025-formatter.md), which has the rest of the style `cairn fmt` applies).

**Invisible characters** are refused, so that source reads the way it compiles ([decision 0095](../docs/decisions/0095-ideas-from-rattle.md)): one that changes the direction text is shown in, shows nothing, or is a tag character or a variation selector (Unicode's format characters, the line and paragraph separators, the fillers that render as nothing, and every variation selector but U+FE0F, which asks for an emoji's colour picture) is error C0126 in code or a comment, with removing it as the fix, and warning C0127 inside a string, with its escape (`"\u{200b}"`) as the fix. A zero-width joiner in a string, which emoji are built from, is allowed. For the same reason a comment inside an interpolation's `{ }` is error C0128: the hole ends at its `}`, so `$"{n // }"` would read as hiding the code after it. `cairn tools` refuses the same characters in a tool's name and drops them from what a model is shown.

**Keywords:**
`async await break class continue else enum eval extend extern false for foreach if in interface is let match private public record return static test this true uses using var when where while with yield`

`opaque` is a word only before `record`, `enum` and `class` ([chapter 6](06-modules-and-packages.md#private-public-and-opaque)); anywhere else it is a name like any other.

Reserved for later: `actor const dyn effect impl macro module new null protected`.

**Literals:**

| Kind | Examples |
|---|---|
| Integers | `42`, `1_000_000`, `0xff`, `0b1010`, `42L` (long) |
| Floating point | `3.14`, `1e-9`, `2.5f` (float) |
| Booleans | `true`, `false` |
| Strings | `"line\n"`, `$"Hello {name}"`, `$"{price:F2}"` (C# format specifiers; a `$` inside the string is only itself, so `$"${price:F2}"` is a price, and `$"hi ${name}"` is warned of, C0131), `"""raw, multi-line"""`, `"\u{1f600}"` (any value up to `10ffff`, half of a surrogate pair included: `"\u{d83d}"`), `"\:frog:"` (an emoji by its GitHub name: [decision 0053](../docs/decisions/0053-emoji-shortcodes.md)) |
| Unit | `()`, the only value of type `void`, as in `Ok(())` |
| Characters | none. A one-character string is a `string`: write `"a"`, never `'a'`. Single quotes are error C0122, with a fix to double quotes, for a character (`'a'`) and for a whole string (`'hello'`) |

## Declarations

```cairn
// Function: return type first. Expression body or block body.
int Add(int a, int b) => a + b;

public double Distance(Point a, Point b) {
    let dx = a.X - b.X;
    let dy = a.Y - b.Y;
    return Math.Sqrt(dx * dx + dy * dy);
}

// Record: immutable data with value equality. Positional parameters become properties.
public record Point(double X, double Y) {
    public double Length() => Math.Sqrt(X * X + Y * Y);
}

// Class: mutable fields, reference identity. No inheritance.
// A constructor has the class's name; `this` is the current object.
// Every field must be set by its initialiser or by the constructor. The constructor sets
// them with statements directly in its body, before any `return` and before using `this`
// in any other way (decision 0017). Initialisers run in order, before the constructor.
public class Counter {
    int count = 0;
    string label;
    public Counter(string label) { this.label = label; }
    public void Increment() { count += 1; }
    public int Value => count;
}

// Static methods belong to the type. There is no mutable static state.
extend Counter {
    public static Counter Named(string label) => Counter(label);
}

// Enum: cases may carry data.
public enum Shape {
    Circle(double Radius),
    Rect(double Width, double Height),
    Empty,
}

// Interface: a set of methods a type can implement (Rust trait semantics).
public interface HasArea {
    double Area();
}

// Implement on the declaration...
record Square(double Side) : HasArea {
    public double Area() => Side * Side;
}

// ...or anywhere else in the same package with `extend`.
extend Shape : HasArea {
    public double Area() => match this {
        Circle(r) => Math.PI * r * r,
        Rect(w, h) => w * h,
        Empty => 0.0,
    };
}

// Generic declarations use C# syntax.
public T Max<T>(T a, T b) where T : Comparable<T> => if (a.CompareTo(b) >= 0) a else b;
```

**Construction has no `new`.** Records, classes and enum cases are built by calling them: `Point(1.0, 2.0)`, `Point(X: 1.0, Y: 2.0)`, `Shape.Circle(2.0)`. A copy with changes uses `with`: `p with { X = 0.0 }`, which gives a field once. Inside a type's members, a field or property named after its own type (`record Line(Product Product, int Qty)`, as C# code often has it) holds no function, so calling that name builds the type: `Product("pen", 2)`, while `Product.Name` reads the field. In the same way a call with type arguments, `Same<int>(2)`, is a generic method of the type, or else a function or a type of that name: any other member called `Same` takes none, and is passed over. **Type arguments go where something takes them.** On a member of the language's own types or modules, an enum's case, a value or a field they do nothing, since the values say what the types are, and are refused (C0318, [decision 0141](../docs/decisions/0141-what-0-2-breaks.md)): `Console.Print<int>(3)`, `ages.Get<int>("Al")`.

**A call may name its arguments:** `Point(Y: 2.0, X: 1.0)`. Those without a name fill the parameters from the first, wherever they're written, so `Point(Y: 2.0, 1.0)` is the same point. Arguments are worked out in the order they're written.

**Visibility:** declarations are visible within their package by default. `public` exports them from the package.

**`extend` adds members to any type.** For a type the program declares, the block's methods, properties and interfaces are the type's own, as if written in its declaration. That is so for every kind of a generic one: `extend Box` and `extend Box<T>`, by its own parameters, are the same, and `extend Box<int>` is refused (C0318). For one it doesn't declare (`extend int`, `extend string`, `extend List<int>`, `extend int?`, a tuple), the block adds its methods and properties to exactly the type written (decision 0062):

```cairn
extend int {
    int Twice() => this * 2;
    bool IsBig => this > 100;
    static int Zero() => 0;
}

Console.Print(3.Twice());      // 6
Console.Print(500.IsBig);      // true
Console.Print(int.Zero());     // 0
```

A member that the type has already may be declared too, a list's `Count` or a `Duration`'s `Plus`, and then **the program's own wins**: all of the program means that one by `xs.Count`, the block's own code included, and a warning says so where it is declared (C0324). A `private` one takes the place too, in files that can't use it (C0246), so it is better off with another name. The library's own code goes on using the library's, and so does a generic function, whose `List<T>` isn't a `List<int>`. So the library can gain a member and break nobody who had one by that name. In place of a field or an enum's case of the library's, the program's is what `x.Name` and `Type.Name` say; a pattern, a `with`, printing and JSON still go by the field or the case. `ToString` and `CompareTo` stay the type's, since the language calls them by itself (C0211). `extend List<int>` says nothing about `List<string>`, and a block has no type parameters of its own. Inside it, another of its members is reached through `this` (`this.Twice()`). One of the language's own types can't be said to implement an interface (`extend int : INamed` is C0229); one of the library's written in Cairn, such as `Duration`, can, and the block is held to it as a declaration is. Its methods declare what they use like any others (chapter 3).

### Deprecated

<!-- unchecked: a fragment: `use:` names `TotalWithTax`, declared elsewhere -->
```cairn
/// What the customer pays.
[Deprecated("Totals now include tax.", use: "TotalWithTax")]
public Money Total(Order order) => Subtotal(order);
```

`[Deprecated]` marks a function, a method, a type, a field or a property as on its way out (decision 0055), and so can a record's positional field, a parameter and an enum case, which are what crosses the wire ([decision 0072](../docs/decisions/0072-serving-state-and-caches.md)). A parameter's uses are the calls that pass it, by name or in its place; its `use:` names the parameter to pass instead, and is said, not fixed. Every use of it is warning C0253, with the message if there is one. Uses inside a declaration that is itself marked, and in its own doc comment, aren't warned about: code on its way out may use what goes with it.

- **`use:` names what replaces it:** a declaration beside it, in the same namespace for a function or a type, or a member of the same type for a member. Each warning then has a fix that writes the new name in place of the old. The fix is certain, so `cairn fix` applies it, only when switching can't change what the call means: the same parameter types and names with no defaults, the same result, type parameters and capabilities, no less visible, and nothing else by that name declared in the caller's file. Otherwise it is a guess. A `use:` that names nothing beside it is error C0254.
- **The arguments are literals:** an optional message, then `use:`, both strings written out. Anything else, or `[Deprecated]` on a constructor, a test or an evaluation, is C0254.
- **It is always a warning.** The next step is removing the declaration.
- **C#'s `[Obsolete]`, and `[deprecated]`, are C0255**, with a certain fix to `[Deprecated]`.
- A module's interface (chapter 6) shows the attribute whole, message and `use:` included.

**One it knows, where nothing reads it, is an error too** ([decision 0141](../docs/decisions/0141-what-0-2-breaks.md)): `[MustUse]` on a method asked for nothing, `[Allow]` on a function allowed nothing, and a second `[Deprecated]` was never read. That is C0326, or the attribute's own code where it has one: C0316 for `[Tool]`, C0298 for `[Name]`, C0254 for `[Deprecated]`, C0320 for `[Replay]`, C0321 for `[Pass]`, `[Runs]` and `[Hostile]`.

**An attribute Cairn doesn't know is an error**, C0292, with the nearest known name as the fix ([decision 0066](../docs/decisions/0066-ideas-from-cpp.md)): a misspelt `[MaxLenght(3)]` would otherwise leave a schema with no limit. The attributes are `[Allow]` and `[Replay]` (tests and evals), `[Pass]` and `[Runs]` (evals), `[Hostile]` (tests), `[Tool]`, `[Range]`, `[MaxLength]`, `[Pattern]` and `[Example]` (tools and schemas, chapter 5), `[Durable]` (chapter 3), `[Js]` (bindings, chapter 7), `[Name]` (JSON, chapter 2), `[Deprecated]`, `[MustUse]` and `[MayGrow]` (an enum of a package's, chapter 6). **Five of them wait for what will act on them, and the build refuses them until then** (C0301, [decision 0109](../docs/decisions/0109-a-limit-that-isnt-held-is-refused.md)): `[Range]`, `[MaxLength]`, `[Pattern]`, `[Example]` and `[Durable]`.

## Statements

<!-- unchecked: a fragment: assumes `DivRem` -->
```cairn
let total = 0;          // immutable binding
let (q, r) = DivRem(17, 5);   // tuple destructuring
var count = 0;          // mutable binding
let name: string = "x"; // explicit type, rarely needed

if (count > 10) { ... } else if (count > 5) { ... } else { ... }

while (queue.Count > 0) { ... }

for (var i = 0; i < n; i++) { ... }

foreach (item in items) { ... }
foreach ((key, value) in map) { ... }
foreach (i in 0..n) { ... }     // 0 to n-1
foreach (i in 0..=n) { ... }    // 0 to n

break; continue; return value;
```

**Each turn of a `for` loop has its own variable** ([decision 0068](../docs/decisions/0068-lessons-from-javascript-and-python-security.md)), as in Go and JavaScript's `for (let ...)`: a lambda made in one turn keeps that turn's value, and the next turn starts from a copy of it before the step runs. A change the body makes to it still reaches the step. `foreach` already gives each turn its own.

**A default argument is worked out at each call**, in the function called: `List<int> acc = []` is a new list every time (decision 0068).

`++` and `--` are statements, not expressions: `i++` can't appear inside another expression.

`break` and `continue` leave the innermost loop around them, and only from its body: not from a loop's condition, step or range, where it would be unclear which loop they mean (as in Rust).

A statement that starts with `match`, `if`, `while`, `for`, `foreach` or `{` ends at its closing brace and needs no `;`, as in Rust. So a following line that starts with `[` or `(` begins a new statement; it doesn't index or call the one before.

**Such a statement may not end in a value** (C0323, [decision 0141](../docs/decisions/0141-what-0-2-breaks.md)). Nothing takes it, and `if (n < 0) { -1 }` in the middle of a function reads as if the function gave `-1` back, where the code after it runs. Write `return -1;` to give it back, `let` before an `if` or a `match` to keep it, or a `;` to drop it: after the value, or after the whole statement. A body that is one statement ends with a `;` of its own, so `foreach (x in xs) seen.Add(x);` is as good as ever.

## Expressions

A block `{ ... }` is an expression: its value is its last expression, written without a semicolon.

<!-- unchecked: a fragment: assumes `score` -->
```cairn
// if is an expression. There is no ?: operator (see below).
let label = if (score > 0.5) "positive" else "negative";

// match is an expression and must cover every case.
let area = match shape {
    Circle(r) => Math.PI * r * r,
    Rect(w, h) when w == h => w * w,
    Rect(w, h) => w * h,
    Empty => 0.0,
};

// `let ... else` binds what a pattern matched, or leaves (decision 0056). The `else` has
// to leave: `return`, `break`, `continue`, or a call that never returns (C0256).
let Some(user) = users.Get(id) else {
    return Err(NotFound(id));
};
Send(user);

// `is` tests a pattern and binds its variables in the code it guards.
if (map.Get(key) is Some(value)) { Console.Print(value); }
while (queue.PopFront() is Some(item)) { ... }

// Lambdas
let double = (int x) => x * 2;
let add = (int a, int b) => a + b;
items.Where(x => x.Active).Select(x => x.Name);
var total = 0;
items.ForEach(x => { total += x.Price; });   // a captured `var` is shared (decision 0019)

// Collections
let primes = [2, 3, 5, 7];                 // List<int>
let ages = ["ada": 36, "alan": 41];        // Map<string, int>
let none: List<string> = [];
let empty: Map<string, int> = [:];

// Strings
let greeting = $"Hello {user.Name}, you have {count} messages";

// Option and Result (chapter 2)
let first = items.First() ?? fallback;     // default when None
let city = user?.Address?.City;            // None if any step is None
let value = Parse(text)?;                  // return early on Err or None

// Unfinished code: fits anywhere; `cairn check` warns with the type it needs (chapter 5)
let path = todo("find the shortest path");
```

**Evaluation goes left to right** ([decision 0066](../docs/decisions/0066-ideas-from-cpp.md)). An operator's left operand runs before its right; a call's arguments run in the order written, and a member call's receiver before them; in `a[i] = f()`, `a` and `i` run before `f()`; and in `x += f()`, `x` is read before `f()` runs, so a change `f()` makes to `x` is overwritten. `&&`, `||`, `??` and `?.` skip their right side as their meaning says. Constants worked out while compiling, replay and the fuzzer rely on this order.

### Operators, highest precedence first

| Operators | Notes |
|---|---|
| `x.y` `x?.y` `f(x)` `a[i]` `x?` | Member access, optional chaining, call, index, propagation |
| `x is P` | Pattern test; binds the pattern's variables where the test is known true |
| `!x` `-x` `await x` | Prefix. `await f()?` means `(await f())?`: the `?` applies to the awaited value |
| `*` `/` `%` | |
| `+` `-` | `+` also joins two strings; a string and anything else is C0290 (chapter 2) |
| `..` `..=` | Ranges |
| `<` `>` `<=` `>=` | |
| `==` `!=` | Value equality for records, enums and strings; identity for classes |
| `&&` | |
| `\|\|` | |
| `??` | Option default |
| `=>` | Lambda |
| `=` `+=` `-=` `*=` `/=` | Assignment; statements only |

## Grammar sketch

Informal EBNF for the parts Phase 1 needs first. The full grammar lands with the parser.

```ebnf
file        = { using | fileUses } { item | statement } ;   (* at most one fileUses *)
using       = "using" path ";" ;
fileUses    = "uses" capList ";" ;
item        = { attribute } [ "public" ] [ "static" ] ( function | record | class | enum | interface | extend | extern | test | eval ) ;
extern      = [ "async" ] "extern" type ident "(" [ params ] ")" [ usesClause ] ";"   (* the clause is required outside the standard library *)
            | "extern" "class" ident "{" { { attribute } [ "static" ] extern } "}" ;   (* chapter 7; a host object and its members, decision 0085 *)
attribute   = "[" oneAttr { "," oneAttr } "]" ;
oneAttr     = path [ "(" args ")" ] ;

function    = [ "async" ] type ident [ typeParams ] "(" [ params ] ")" [ usesClause ] [ whereClause ]
              ( "=>" expr ";" | block ) ;
usesClause  = "uses" capList ;
capList     = path { "," path } ;                       (* `Db.Read`; `Nothing` on a function type only *)
params      = param { "," param } ;
param       = { attribute } type ident [ "=" expr ] ;

record      = "record" ident [ typeParams ] "(" [ params ] ")" [ ":" types ] ( ";" | "{" { member } "}" ) ;
class       = "class" ident [ typeParams ] [ ":" types ] "{" { member } "}" ;
enum        = "enum" ident [ typeParams ] [ ":" types ] "{" case { "," case } [ "," ] { member } "}" ;
case        = ident [ "(" params ")" ] ;
interface   = "interface" ident [ typeParams ] "{" { signature ";" } "}" ;
extend      = "extend" type [ ":" types ] "{" { member } "}" ;
test        = "test" string block ;
eval        = "eval" string "foreach" "(" ident "in" expr ")" block ;

type        = path [ "<" types ">" ] [ usesClause ] [ "?" ] | "(" types ")" ;   (* `uses` on a function type: chapter 3 *)
pattern     = "_" | literal | ident | path [ "(" patterns ")" ] | "(" patterns ")" | "[" [ listItem { "," listItem } ] "]" ;
listItem    = pattern | ".." ;   (* ".." at most once, binding nothing *)
```

## Differences from C#

| C# | Cairn | Why |
|---|---|---|
| `new Point(1, 2)` | `Point(1, 2)` | One way to construct; matches enum cases |
| `null`, `Nullable<T>` | `Option<T>`, written `T?` | No null (decision 0002) |
| Exceptions, `try`/`catch` | `Result<T, E>` and `?` | One error model |
| `c ? a : b` | `if (c) a else b` | Postfix `?` propagates errors, so `?:` would be ambiguous |
| `switch` | `match`, exhaustive | Enums with data |
| `const int X = 3;`, `int x = 3;` | `let X = 3;`, `var x = 3;`, or with the type, `var x: int = 3;` | One way to declare a local |
| `int[]`, `string[]` | `List<int>`, `List<string>` | One list type; a fixed block of numbers is a `Buffer<T>` |
| `struct P { public int X; }` | `record P(int X);` | Data is a record |
| `public int X { get; set; }` | `public int X = 0;` | A class's field is read and set as it is |
| `do { ... } while (c);` | `while (true) { ...; if (!c) { break; } }` | One loop with a condition |
| `async Task<User> Load()` | `async User Load()` | `async` already says that it is a task (chapter 4) |
| `Console.WriteLine(x)` | `Console.Print(x)` | |
| `&`, `\|`, `^`, `~`, `<<`, `>>` | none yet | |
| `var` (mutable) | `let` immutable, `var` mutable | Immutable by default |
| Class inheritance | Interfaces and composition | Simpler model, Wasm GC-friendly |
| `foreach (var x in xs)` | `foreach (x in xs)` | The binding is always immutable |
| `x++` as an expression | Statement only | No order-of-evaluation puzzles |
| `if (x is not Some(v)) return ...;`, then `v` | `let Some(v) = x else { return ...; };` | Rust's form: the names a guard binds are declared where they start, and the `else` must leave (decision 0056) |
| `[first, .. var rest]` | `[first, ..]`, then `xs[1..]` | `..` binds nothing: the copy a slice makes is written where it happens (decision 0056) |
| `Assert.Equal` from a test library | Built in: `test` blocks and `Assert` | Tests ship with the language; `cairn test` gives each one a fresh copy of the program ([decision 0024](../docs/decisions/0024-tests.md)) |

**Written as another language writes it.** These, and what JavaScript, Python and Rust write differently (`function f(a) { }`, `for (x of xs)`, `x === y`, `a and b`, `import x from "y"`, text in backticks, `println!(x)`), are error C0130, or an older code where one means the same (C0112 `new`, C0113 `null`, C0114, C0117 a cast). Each is one error, which says what Cairn has instead and offers it as a fix where the rewrite is mechanical, and is read as what it means, so the rest of the file is still checked. None of these words is taken from a program: `function`, `import`, `switch`, `and` and `type` are ordinary names, and a habit is known only by what can't be Cairn.
