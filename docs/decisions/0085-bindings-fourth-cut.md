# 0085: The bindings' fourth cut: borrowed functions, host objects, untyped values, host streams, and a page kit

- Status: accepted (v0); built 14 and 15 December 2026 (what was built differently is under "As built", at the end); it settles what [0048](0048-uses-checked-and-the-first-bindings.md) left for `extern`'s last cut, and amends how 0048 wrote an `extern class`'s members
- Date: 2026-12-14

## Context

Three cuts of `extern` are built (decisions 0069 to 0071): numbers, text, records, collections and `Bytes` cross, checked where they land; `async extern` came forward with `Std.Http` (0078). What is left of milestone 6's bindings is what 0048 named and nothing has built: a function handed to JavaScript, a host object (`extern class`), untyped JavaScript (`JsValue`), a stream from the host, and the two namespaces that need them, `Std.Dom` and the part of `Std.Crypto` that holds no key.

0048 decided most of the rules: a function handed over is borrowed, and the loader holds JavaScript to it; a host object is a handle with no fields; outside the standard library a member of one declares `Ffi`; holding a `JsValue` needs nothing and reading it needs `Ffi`; a page's events arrive as streams, so the standard library hands the host no function to keep.

As the compiler stands: `extern class` doesn't parse; a function type or a `JsValue` in an `extern` checks and is refused by the build (C0301); and the loader refuses any entry into a program while it is calling JavaScript (decision 0068's thirteenth item), tried on 14 December 2026, so a borrowed function will be the one way in.

## Options

Four questions were put to the project's owner.

**How a host object's methods are written.** (1) In the class's body, `canvas.FillRect(1, 2)`. (2) As 0048 had it: free functions that take the object first, with `method: true`, `FillRect(canvas, 1, 2)`.

**What Cairn code can do with a `JsValue`.** (1) Hold it, pass it back, and turn it into a Cairn type with a check. (2) Also read its properties, set them and call its methods by name.

**Whether JavaScript may keep a function.** (1) Borrowed functions only, with what happens later arriving as a stream. (2) Kept functions too, with a handle to release them.

**How much of the page.** (1) A small kit: enough for a form or a chat page. (2) That and the 2D canvas. (3) None in milestone 6.

## Decision

Chosen by the project's owner: the first of each.

### A function handed to JavaScript

```cairn
[Js("forEach", module: "lists")]
extern void Each(List<int> items, Func<int, void> visit) uses Ffi;

Each([1, 2, 3], n => Console.Print(n));
```

- **An `extern`'s parameter may be a function.** JavaScript receives a function good for the length of the call: until a plain `extern` returns, and for an `async extern` until its promise settles or its task is cancelled. Called after that, it throws.
- **What JavaScript passes it is checked as any value coming in**, before any of the function runs: a wrong one throws a `TypeError` to the JavaScript that called, naming where. What it gives is copied out.
- **A function handed to a plain `extern` can't wait**: its type gives no `Task`. Nothing can pause the JavaScript between the program and the function. One handed to an `async extern` may, and JavaScript then gets a promise.
- **While the function runs the program is running again**, and may call other bindings. It is still the only way in: the loader refuses every other entry during a binding's call, as it does today.
- **A panic in the function is a panic of the program.** It passes through the JavaScript that called, which can't keep it: the instance is over.
- **What the function uses is asked of the caller**, as for any borrowed function (chapter 3).
- **Not in this cut**, each refused by name: a function JavaScript keeps (a `uses` clause on the parameter's type, which 0048 allows), a function inside a record or a list, a function among a handed function's own parameters, and a function that comes from JavaScript.

### A host object

```cairn
[Js("Image", module: "pictures")]
extern class Picture {
    [Js(new: true)]
    extern static Picture Load(Bytes data) uses Ffi;

    extern void Rotate(double degrees) uses Ffi;           // the method `rotate`

    [Js("width", get: true)]
    extern int Width() uses Ffi;                            // the property `width`

    [Js("title", set: true)]
    extern void SetTitle(string title) uses Ffi;
}

let picture = Picture.Load(data);
picture.Rotate(90.0);
```

- **An `extern class` is a handle**: no fields, nothing to construct in Cairn, no interfaces and no type parameters. Cairn code holds one, passes it, puts it in a record or a list, and compares two with `==`, which says whether they are the same object. It has no text beyond its type's name, and is no key of a map, no item of a set and no JSON.
- **Its members are `extern` methods in its body**, called as methods. This amends 0048, which wrote them as free functions taking the object first. A member binds the JavaScript method of its own name in camelCase (`Rotate` is `rotate`), as JSON names are written (0078); `[Js("name")]` says another; `get: true` or `set: true` binds a property; and `new: true` on a `static` member constructs one with `new`, from the constructor the class's own `[Js(...)]` names.
- **A value coming in is an object, never `null` or `undefined`** (that is `Picture?`). Where the class's own `[Js(...)]` names a constructor, a global or a module's export, a value coming in must be an instance of it; with none, any object is taken.
- **Every member has a `uses` clause, and outside the standard library it includes `Ffi`** (0048): from one JavaScript object every other can be reached.

### An untyped value

- **A `JsValue` holds any JavaScript value.** Cairn code can keep it, put it in a record, and hand it back through a binding. Holding one needs nothing.
- **`value.As<T>()` turns it into a `T`**, with the checks a binding's result gets, and gives a `Result<T, JsError>`. It needs `Ffi`, since reading a JavaScript value can run JavaScript.
- **Nothing else.** It isn't read by property, called, compared, printed or hashed. A property or a method is reached through a typed `extern`, which is where the checks are.

### A stream from the host

```cairn
[Js("ticks", module: "clock", signal: true)]
async extern Stream<int> Ticks(int everyMs) uses Clock;

await foreach (n in Ticks(1000)) { ... }
```

- **An `async extern` may give a `Stream<T>`**: the JavaScript function gives an async iterable, and each item it yields is checked as a value coming in.
- **It is pulled**: the iterable is asked for its next item when the loop asks. Leaving the loop, or cancelling the task, tells the iterable it is done (`return()`), so the JavaScript can let go of what it listens to; with `signal: true` it is also handed a signal that says so.
- **How it fails is in its type**, as for any binding and as decision 0083 has it for streams: with `Stream<Result<T, JsError>>`, an item of the wrong shape or an exception from the iterable is the stream's last item; with a plain `Stream<T>`, either is a panic.
- **What arrives while nobody is asking is the JavaScript's to hold**, and a binding says what it holds (0048).

### `Std.Dom`, a page kit, under `Dom`

| Written | Gives |
|---|---|
| `Dom.Find(selector)`, `Dom.FindAll(selector)`, `Dom.Create(tag)`, `Dom.Body` | An `Element?`, a `List<Element>`, a new `Element`, the page's body |
| `element.Find(selector)`, `element.FindAll(selector)` | The same, inside it |
| `element.Text`, `SetText(text)`; `Value`, `SetValue(text)` | Its text, and a field's value |
| `element.Attribute(name)`, `SetAttribute(name, value)`, `RemoveAttribute(name)` | An attribute, as a question (`string?`) |
| `element.Classes`, `AddClass(name)`, `RemoveClass(name)` | Its classes |
| `element.Append(child)`, `Remove()`, `Clear()`, `Focus()`, `ScrollIntoView()` | The tree, and where the page looks |
| `element.Clicks()`, `Inputs()`, `Submits()`, `Keys(keys:, preventDefault:)` | Events, each a stream: a `Click`, the field's value, a `Submit`, a `KeyPress` |

- **Text, never markup.** Nothing in the kit takes a string of HTML. `Create("script")` gives nothing to run; `SetAttribute` sets no attribute whose name begins `on`, no `srcdoc`, and no `javascript:` address in an attribute that takes one. What it refuses isn't set, and a warning is logged. So text from a user or a model, put on the page through this kit, is text.
- **Events are streams**, and the kit hands the page no function to keep (0048). Listening starts when a stream is first asked for an item and stops when its loop is left. Up to 256 events wait for a loop that is busy; past that the oldest is dropped and a warning logged, once a stream.
- **What must be settled while the browser delivers the event is said when subscribing.** `Submits()` keeps the browser from sending the form itself. `Keys(keys: ["Enter", "Escape"], preventDefault: true)` gives those keys and keeps the browser from acting on them; every other key passes untouched. That settles, for this cut, what 0048 left open about an event sometimes let through: by the event's key, and not yet by anything else of it.
- **`Element` is an `extern class` of the standard library**, so a program's own binding can take one: what the kit lacks (the canvas, media, storage) is bound by hand, under `Ffi`.
- **A browser only.** A program that uses `Dom` is refused when it loads anywhere else, and in a test unless the test allows it (0048).

### `Std.Crypto`, the part with no key

Built with this cut as `docs/stdlib.md` lists it (decisions 0036 and 0075): `Crypto.Sha256`, `Crypto.Sha512`, `Crypto.Equal`, an Ed25519 `PublicKey.Verify`, and `P256PublicKey` with `ImportJwk`, `ImportCose` and `Verify`. Each is an `async` call to the host's Web Crypto and needs no capability. Nothing about them is decided here.

## Why

- **Methods in the body, because that is what gets written.** A binding is read beside the TypeScript it binds, where `picture.rotate(90)` is a method. A model writing Cairn writes `picture.Rotate(90.0)` first; making that an error to teach a spelling nobody else uses would buy nothing. The rules 0048 gave the members are untouched.
- **A `JsValue` that can only be converted keeps untyped JavaScript at the edge.** A property read by name is a check that happens at run time, on a name nobody checked the spelling of. One more `extern` line makes it a type. The escape hatch still exists: it is `Ffi`, and it is typed.
- **A function JavaScript keeps is where the hard bugs are**: when it may run, what the program was in the middle of, and who frees it. A stream answers "later" with rules Cairn already has (0060): it is asked for, it is left, and leaving cleans up. Nothing on the roadmap needs a kept function that a stream can't do.
- **A small page kit, because a chat page is the page an AI product has.** With streamed answers (0083) it makes the whole of one in Cairn, server and page; and a kit with no way to put markup on the page is one a model's output can't inject into. The canvas is drawing, which no AI product is waiting on.
- **The loader already has the door.** It refuses every entry during a binding's call; a borrowed function is the one exception 0068 named, so the rule stays one sentence.

## Consequences

- Syntax: `extern class Name { ... }` with `extern` members (chapter 1's grammar had `extern class ident ;`), `[Js(...)]` on a class, and `new:`, `get:` and `set:` in the attribute.
- The checker: a member's rules (a `uses` clause, `Ffi` outside the standard library, no body), what an `extern class` value can't do (a key, JSON, text), a function type as an `extern`'s parameter and nowhere deeper, a function that waits handed to a plain `extern`, and `As<T>()`. The new errors get their codes when built; what this cut leaves out is C0301, naming it.
- The loader: a borrowed function's wrapper and its revoking, the `instanceof` check, `As<T>()` through the checks that exist, and a host stream's pulling and its `return()`.
- `Std.Dom` and `Std.Crypto` are files of the standard library like `Std.Http` (0077), over the loader's own modules.
- Tests: bindings in Node for everything but the page; the page kit in Chromium, Firefox and Safari through the hosts' tests, which serve a page already.
- Chapter 7 says the members' new form now, and the rest when built.
- To be built in this order: `extern class` and its members; borrowed functions; `JsValue` and `As<T>()`; host streams; `Std.Crypto`'s keyless part; `Std.Dom`; then an example of a chat page with its server.

## Open

- **A function JavaScript keeps, and a function from JavaScript**: allowed by 0048, unbuilt until something needs one.
- **A list or an option of functions, borrowed as one function is** (0048's own open question).
- **A page in a test.** Nothing here gives a test a page to run against; a program's page code is tested in a browser.
- **A decision made from an event's own data, beyond its key**, while the browser delivers it.
- **The canvas, animation frames and `Std.Time`'s ticks**, which chapter 7 pairs with the page.
- **Raw HTML through a type that says it was made safe**: with the framework, if at all.

## As built

Built 14 and 15 December 2026, and reviewed by three independent agents on 15 December. What
differs from the record above, or settles what it left to the build:

- **What reads the page is a method**: `element.Text()`, `Value()`, `Classes()` and
  `Dom.Body()`, where the table writes properties. A property can't say what it uses.
- **No `script` element is written to**, whoever made it: the review found that a data block
  the page holds (`<script type="application/json">`), given a type that runs and a text,
  ran them. `SetText`, `Append` and `Clear` do nothing on one, and its `type` and `src` are
  left as they are.
- **An address is one of a few schemes**: `http`, `https`, `mailto`, `tel`, a picture as
  `data:`, or one on the page's own site. Refusing `javascript:` alone let a frame run a
  `data:` page. `Create("base")` gives a `span`, and `http-equiv` isn't set: each sent the
  page's own addresses, or the page itself, elsewhere.
- **Bad input to the kit is refused with a warning**, not a panic: a selector that isn't
  one, a class name with a space. Each refusal's warning is logged once; an overflowing
  stream's, once a stream.
- **A stream from the host calls its JavaScript when it is first asked for an item**, not
  when it is made: one that is never read runs nothing, as chapter 4 has it. It is told
  it's done however it ends: left, cancelled, a wrong item, an exception, or the program's
  end, which takes a page's listeners off with it.
- **A binding has no type parameters** (C0274), and an `extern` member is written in its
  `extern class` and nowhere else (C0277). `static` comes before `extern`: the example under
  "A host object" writes `extern static`, which doesn't parse.
- **A `public` function that takes a host object isn't exported**: an export is called with
  whatever the host passes, which nothing checks.
- **A panic ends the instance whether the program waits or not**, and a lent function
  called after it throws.
- **Still refused by name** (C0301): a function that waits, lent to an `async extern`.

