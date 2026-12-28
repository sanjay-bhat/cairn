# Cairn for people who know TypeScript or C#

One page, and most of what you need to write a first program. Cairn looks like C#, has no `null` and no exceptions, and is fussy at the one moment you want it to be: before anything runs. Every line in a Cairn column below is compiled on each change to this page, so none of it is a rumour.

The whole language, chapter by chapter, is [the reference](../spec/README.md). Every member of `string`, `List`, `Map` and the rest is in [the built-in types](stdlib.md), and what a `using` opens is in [the standard library](standard-library.md).

## You would write, Cairn writes

<!-- rows: record Trip(string City, int Days); record Error(string Why); -->
| You would write | Cairn writes |
|---|---|
| `const n = 3;` (TypeScript) or `int n = 3;` (C#) | `let n = 3;` |
| `let n = 3; n += 1;` (TypeScript) | `var n = 3; n += 1;` |
| `const n: number = 3` | `let n: int = 3;`, or `long`, `double`, `float` or `byte` |
| `` `${name} is ${age}` `` | `let name = "Ana"; let age = 41; Console.Print($"{name} is {age}");` |
| `price.toFixed(2)` | `let price = 9.5; Console.Print($"{price:F2}");` |
| `String(n).padStart(2, "0")` | `let n = 7; Console.Print($"{n:D2}");` |
| `text.length`, `text.toUpperCase()` | `let text = "hi"; Console.Print($"{text.Length} {text.ToUpper()}");` |
| `text.slice(1, 3)` | `let text = "hello"; Console.Print(text[1..3]);` |
| `function area(w: number, h: number): number { ... }` | `int Area(int w, int h) { return w * h; }`, or `int Double(int n) => n * 2;` |
| `(x) => x * 2` | `let f: Func<int, int> = x => x * 2;` |
| `ok ? "yes" : "no"` | `let ok = true; let said = if (ok) "yes" else "no";` |
| `for (const x of xs)` | `let xs = [1, 2]; foreach (x in xs) { Console.Print(x); }` |
| `xs.forEach((x, i) => ...)` | `let xs = [1, 2]; foreach ((i, x) in xs.Indexed()) { Console.Print(i + x); }` |
| `new Trip("Oslo", 3)` or `{ city: "Oslo", days: 3 }` | `let t = Trip("Oslo", 3); let u = Trip(City: "Oslo", Days: 3);` |
| `{ ...trip, days: 4 }` | `let t = Trip("Oslo", 3); let longer = t with { Days = 4 };` |
| `xs.map(f)`, `xs.filter(f)` | `let xs = [1, 2, 3]; let ys = xs.Where(x => x > 1).Select(x => x * 10);` |
| `xs.reduce((a, x) => a + x, 0)` | `let xs = [1, 2, 3]; let total = xs.Sum(); let product = xs.Fold(1, (a, x) => a * x);` |
| `xs.push(4)`, `xs.length` | `var xs = [1, 2]; xs.Add(4); Console.Print(xs.Count);` |
| `[...xs]` | `let xs = [1, 2]; let copy = xs[..];` |
| `xs.find(f)`, which may be `undefined` | `let xs = [1, 2]; let found: int? = xs.Find(x => x > 1);` |
| `parseInt(text)`, which may be `NaN` | `let n: int? = int.Parse("41");` |
| `value ?? 0` | `let value: int? = None; let n = value ?? 0;` |
| `trip?.city` | `let trip: Trip? = None; let city: string? = trip?.City;` |
| `null`, `undefined` | `let nothing: string? = None; let something: string? = Some("here");` |
| `throw new Error("no")` | `Result<int, Error> Half(int n) => if (n % 2 == 0) Ok(n / 2) else Err(Error("odd"));` |
| `Math.floor(x)` as a whole number | `let n = int(2.7); let whole: double = Math.Floor(2.7);` |
| `a === b` on two objects' contents | `Console.Print(Trip("Oslo", 3) == Trip("Oslo", 3));` |
| `console.log(x)` | `Console.Print("hello");` |

Names are `PascalCase` for types, functions and members, and `camelCase` for locals and parameters. Nothing is imported to use any of the above.

Three things that surprise people:

- **A local starts with `let` or `var`, never with its type.** Where C# has `List<string> names = [];`, Cairn has `var names: List<string> = [];`. Most of what a model gets wrong in its first Cairn is this one line.
- **There is no `new`.** `Trip("Oslo", 3)` makes one.
- **There is no implicit conversion.** With an `int` called `n`, `n + 1.5` is an error, and `double(n) + 1.5` isn't.

## Enums that carry data

An enum's case can hold values. It is TypeScript's tagged union, with the tag looked after for you.

```cairn
enum Payment {
    Cash,
    Card(string Last4),
    Transfer(string Bank, int Days),
}

string Describe(Payment p) => match (p) {
    Cash => "cash",
    Card(last4) => $"card ending {last4}",
    Transfer(bank, days) when days > 2 => $"{bank}, slowly",
    Transfer(bank, _) => $"{bank}",
};

Console.Print(Describe(Payment.Card("4242")));
Console.Print(Describe(Payment.Transfer("Post", 5)));
```

`match` gives a value, and must cover every case: add one to the enum and the compiler lists each `match` that has not heard of it. `_ => ...` covers the rest. The arms are a list, so each ends with `,`, one that leaves the function too: `Err(e) => return Err(e),`.

## Something that may be missing: `Option`

`string?` is short for `Option<string>`: `Some("text")` or `None`. A `string` is never missing, so there is nothing to check for.

```cairn
let ages = ["Ana": 41, "Bo": 7];

let age: int? = ages.Get("Cy");          // None: a question, answered
let counted = ages.Get("Ana") ?? 0;      // 41, or 0 if she isn't there

if (ages.Get("Bo") is Some(years)) {     // `years` is an int in here
    Console.Print($"Bo is {years}, and {counted} is Ana");
}

let said = match (age) {
    Some(n) => $"{n}",
    None => "nobody of that name",
};
Console.Print(said);
```

## Something that may fail: `Result`

Nothing is thrown and nothing is caught. A function that can fail says so in its type, and gives `Ok(value)` or `Err(why)`.

```cairn
enum BadOrder { NotANumber(string Text), TooMany(int Wanted) }

Result<int, BadOrder> ReadCount(string text) {
    if (int.Parse(text) is Some(n)) {
        return if (n > 100) Err(BadOrder.TooMany(n)) else Ok(n);
    }
    return Err(BadOrder.NotANumber(text));
}

// `?` hands the `Err` to whoever called, and goes on with the value.
Result<int, BadOrder> Both(string a, string b) => Ok(ReadCount(a)? + ReadCount(b)?);

match (Both("2", "500")) {
    Ok(n) => Console.Print($"{n} in all"),
    Err(NotANumber(text)) => Console.Print($"{text} isn't a number"),
    Err(TooMany(n)) => Console.Print($"{n} is too many"),
}
```

A bug is another matter. `xs[9]` past the end of a list **panics**: it stops the program and says where. When you don't know that the place is there, ask with `xs.Get(9)`, which gives an `Option`.

## Constants

A `let` at the top of a program of one file, or of a project's `src/main.crn`, is an ordinary value: any expression will do, and the type is worked out.

In a project's other files a top-level `let` is a **constant** that the whole project can use. The compiler works it out, so it holds numbers, strings and `bool`s, operators and other constants, and calls nothing. Say its type unless it is a single literal:

```cairn
let HoursInADay = 24;
let MaxHours: int = 14 * HoursInADay;
let Greeting: string = $"at most {MaxHours} hours";
```

## Dates and times

`Instant` is a moment in UTC and `Duration` is a length of time. Reading the clock is something a program has to be allowed to do, hence `uses Clock`; arithmetic is free.

```cairn
using Std.Time;

uses Clock;

let now = Time.Now();
let due = now.Plus(Duration.Days(14));
Console.Print(due.Since(now).TotalSeconds);
Console.Print(due);                                   // 2027-01-07T09:30:00.000Z
Console.Print(now < due);

if (Instant.Parse("2026-12-24T08:00:00Z") is Some(start)) {
    Console.Print(now.Since(start));
}
```

**There is no calendar yet**: no `Year`, no `Month`, no time zones, no "the first of next month". Until there is, work those out in JavaScript and pass them in, or take what you need from the text, which is always `yyyy-mm-ddThh:mm:ss.mmmZ`:

```cairn
using Std.Time;

int? YearOf(Instant t) => int.Parse($"{t}"[0..4]);
```

## Sorting

`Sort` and `SortBy` sort the list itself, and are stable. To keep the original, copy it first with `xs[..]`. There is no comparison function: say what to sort by.

```cairn
record Trip(string City, int Days);

var trips = [Trip("Oslo", 3), Trip("Rome", 7), Trip("Bonn", 3)];
trips.SortBy(t => t.City);                 // by one thing
trips.SortBy(t => -t.Days);                // largest first
trips.SortBy(t => (-t.Days, t.City));      // then by another

let shortest: Trip? = trips.MinBy(t => t.Days);
Console.Print($"{trips[0].City}, {shortest is Some(_)}");
```

## Maps

```cairn
var stock = ["pen": 3, "ink": 0];          // `[:]` is an empty one

stock["cap"] = 9;                          // adds or replaces
let pens = stock.Get("pen") ?? 0;          // may not be there
let ink = stock["ink"];                    // you know that it is; panics if it isn't
stock.Remove("ink");

foreach ((name, count) in stock) {         // in the order they were added
    Console.Print($"{name}: {count}");
}

let longest = ["ant", "bee", "crow"].GroupBy(w => w.Length);
Console.Print($"{pens} {ink} {stock.ContainsKey("cap")} {longest.Count}");
```

## What a program may do

A function that reaches the outside world says so with `uses`, and so does everything that calls it. Whoever runs the program grants it, or doesn't:

```cairn
using Std.Http;

async Result<string, HttpError> Fetch(string url) uses Net {
    let answer = (await Http.Get(url))?;
    return Ok(answer.Text());
}
```

Files, what follows `--` on the command line, and what is piped in ([more](your-own-program.md#files-arguments-and-what-is-piped-in)):

```cairn
using Std.Fs;

uses Fs.Read, Stdin;

// cairn run --grant "Fs.Read(./notes),Stdin" words.crn -- notes/today.txt
foreach (path in args) {
    let text = (await Fs.ReadText(path))?;
    Console.Print($"{text.Split(" ").Count} words in {path}");
}
while (await Console.ReadLine() is Some(line)) {
    Console.Print(line.ToUpper());
}
```

A grant names the folder, and the program gets at nothing outside it. There is [a database](database.md) too.

## Classes

A record is a value: two with the same contents are equal, and `with` makes a changed copy. A class is a thing with a life of its own: its fields change, everyone who holds it sees the change, and it equals only itself. Reach for a record first.

```cairn
class Counter {
    int count;

    public Counter(int start) {
        count = start;
    }

    public int Count => count;

    public int Next() {
        count += 1;
        return count;
    }
}

let counter = Counter(5);
counter.Next();
Console.Print(counter.Next());             // 7
```

The constructor is written in the body, as above, and not after the class's name. A field is read and set as it is, so there is no `{ get; set; }`: `int count = 0;` is all of one.

## Tests

A `test` block sits beside what it tests, or in a project's `tests` folder. `npx --no-install cairn test` runs them, and no build carries them.

```cairn
int Double(int n) => n * 2;

test "doubling" {
    Assert.Equal(Double(4), 8);
    Assert.True(Double(0) == 0);
}
```

## Calling it from TypeScript

What is marked `public` is what the outside can call. Say `pricing.crn` is:

```cairn
public record Line(string Name, int Cents, string? Note = None);

/// What the lines come to.
public int Total(List<Line> lines) => lines.Select(l => l.Cents).Sum();
```

With the [Vite or Rollup plugin](../npm/cairn-lang/README.md#in-a-bundler) TypeScript imports it like any module, with types:

```ts
import { Total } from "./pricing.crn";

Total([{ Name: "pen", Cents: 120 }]);
```

Without a bundler, `npx --no-install cairn build pricing.crn` writes `pricing.mjs` and its types:

```ts
import { instantiate } from "./pricing.mjs";

const { functions } = await instantiate();
functions.Total([{ Name: "pen", Cents: 120 }]);
```

What crosses is copied and checked as it goes in, so a wrong value is an error that names it. Names stay as Cairn writes them, capitals and all. [How each type crosses](../spec/07-runtime.md#from-typescript) is one table.

## When you get stuck

- **The compiler's messages** are written to be acted on, and most of them end with the fix. Every code is in [the list](errors.md).
- **`npx --no-install cairn check --format json`** gives the same to a tool or a model.
- **A file full of examples** beats a page of prose: the [sample programs](../examples/) each have their own tests.
