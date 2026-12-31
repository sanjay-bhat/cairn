# Your own program, with a key it can't read

Ten minutes, Node 24.20 or later. You will write a small Cairn program that calls a web service with a key, run it so that it can use the key and never see it, and test it. For running programs a *model* wrote, start with [the quick start](quick-start.md).

## 1. Install

```sh
mkdir books && cd books
npm init -y
npm install --ignore-scripts cairn-lang
```

## 2. A service to practise on

It answers only a request with the right key, which is made up. Save it as `service.mjs`:

```js file=service.mjs
import { createServer } from "node:http";

createServer((req, res) => {
  let body = "";
  req.on("data", (part) => (body += part));
  req.on("end", () => {
    const say = (status, value) => res.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(value));
    if (req.headers.authorization !== "Bearer made-up-key-42") return say(401, { error: "wrong key" });
    if (req.method === "POST") return say(201, { ordered: new URLSearchParams(body).get("title") });
    say(200, [{ title: "Orbital", price: 9.5 }, { title: "James", price: 14 }]);
  });
}).listen(8431, "127.0.0.1");
```

Start it in a second terminal, in the same folder, and leave it running:

```sh serve
node service.mjs
```

## 3. The program

A project is a folder with a `cairn.toml`. This one also says what the program may do: reach one address, and send one key there. Save it as `cairn.toml`:

```toml file=cairn.toml
[package]
name = "books"
version = "0.1.0"
cairn = "0.2"

[run]
grant = ["Net(127.0.0.1:8431)"]

[run.secrets]
BOOKS_KEY = "127.0.0.1:8431"
```

`cairn` is the oldest Cairn the project works with ([what v0.2 promises](promises.md)). `BOOKS_KEY` is the name of an environment variable. The key's text is never written here. It goes in the header `Authorization`; for another one, write `"127.0.0.1:8431 in x-api-key"`, and send it with `Auth.Header("x-api-key", key)`. A secret listed here needs no grant of its own, though the program still says `uses Env`.

What the program works out goes in a file of its own, with its test beside it. Save it as `src/books.crn`:

```cairn file=src/books.crn
record Book(string Title, double Price);

/// The cheapest book, or `None` if there are none.
Book? Cheapest(List<Book> books) {
    var best: Book? = None;
    foreach (b in books) {
        if (best is Some(kept) && kept.Price <= b.Price) { continue; }
        best = Some(b);
    }
    return best;
}

test "the cheapest book is the one chosen" {
    let books = [Book("James", 14.0), Book("Orbital", 9.5)];
    Assert.Equal(Cheapest(books), Some(Book("Orbital", 9.5)));
    Assert.Equal(Cheapest([]), None);
}
```

And what it does, `src/main.crn`:

```cairn file=src/main.crn
using Std.Env;
using Std.Http;

uses Env, Net;

let service = "http://127.0.0.1:8431/books";
let key = Env.Secret("BOOKS_KEY")?;
let answer = (await Http.Get(service, auth: Auth.Bearer(key)))?;
let books = answer.Json<List<Book>>()?;
if (Cheapest(books) is Some(book)) {
    let order = (await Http.Post(service, Body.Form(["title": book.Title]), auth: Auth.Bearer(key)))?;
    Console.Print($"{order.StatusCode} {order.Text()}");
}
Console.Print($"the key is {key}");
```

JSON names start with a small letter: `Title` is read from `title`, and written as it. A field that the JSON may leave out is a type with `?`, such as `double? Price`: a default value in the record doesn't cover for it.

`?` ends the program with the reason if a step fails: the key isn't set, no answer came, or the answer wasn't a list of books.

## 4. Run it

```sh env
export BOOKS_KEY=made-up-key-42
```

(In PowerShell: `$env:BOOKS_KEY = "made-up-key-42"`.)

```sh run
npx --no-install cairn run
```

```text output
201 {"ordered":"Orbital"}
the key is Secret(***)
```

The service got the key and the program never had it. The host puts it in as each request leaves, over `https` or to this machine, and takes it out of whatever comes back.

## 5. Try to get the key out

- **Print it:** `key.Reveal()` doesn't compile until the program says `uses Reveal`, and then doesn't run until you grant `Reveal`.
- **Send it somewhere else:** change `service` to `https://example.com`. The request is refused before it leaves: *this run may not reach `example.com`*. Grant that address too, and the key still goes only where `[run.secrets]` says.
- **Write it into the body:** `Body.Text($"{key}")` doesn't compile, since the service would be sent `Secret(***)`.

What it can't stop is a service that hands your key back in disguise, such as reversed: [the threat model](threat-model.md) has the whole list.

## 6. Test it

A `test` block sits beside what it tests, or in a file under `tests/`:

```sh run
npx --no-install cairn test
```

A test is never given a key, and reaches the network only if it says `[Allow(Net)]` and you run `cairn test --grant Net`. With `[Replay("recordings/orders.jsonl")]` its requests are answered from that file and nothing is sent: `cairn test --record` fills the file once, or you write what the service says, its failures too ([how](../spec/05-ai.md#tests-with-recorded-web-calls)). Give a function that takes a `Secret<string>` one made with `Secret.Of("anything")`. In a file on its own, with no `cairn.toml`, the program's own statements run before each test, so a program that needs a key fails its tests there: keep the two apart, as here.

Two questions a test can't answer have their own tools, once your program asks a model. Did changing the prompt make it better? [An `eval`](../spec/05-ai.md#evals) scores it over a file of examples, and in CI it costs nothing. What could it be made to do, if somebody talked the model round? [`[Hostile]`](../spec/05-ai.md#a-model-that-was-taken-over) on a test finds out.

## Files, arguments and what is piped in

A program reads files in the folders you name, and no others. Say `notes/today.txt` has a few lines in it, and `lines.crn` is:

```cairn
using Std.Fs;

uses Fs.Read, Stdin;

/// How many of `lines` say something.
int Full(List<string> lines) => lines.CountWhere(l => !l.Trim().IsEmpty);

foreach (path in args) {
    let text = (await Fs.ReadText(path))?;
    Console.Print($"{Full(text.Split("\n"))} {path}");
}
if (args.IsEmpty) {
    Console.Print(Full((await Console.ReadAll()).Split("\n")));
}
```

What follows `--` is the program's, as `args`:

```sh
npx --no-install cairn run --grant "Fs.Read(./notes),Stdin" lines.crn -- notes/today.txt
```

With nothing after it, this one counts what is piped in:

```sh
cat notes/today.txt | npx --no-install cairn run --grant "Fs.Read(./notes),Stdin" lines.crn
```

- **`Fs.Read(./notes)`** lets it read what is in `notes`. **`Fs(./notes)`** lets it change that too: write, add to, take away. In a project, `grant = ["Fs.Read(./notes)"]` under `[run]` in `cairn.toml` says it once.
- **What it can't reach there:** anything through a link, and names that start with a dot, where keys and settings are kept. Ask for `../service.mjs` and you get `Refused`, not the file.
- **A folder to write in should hold only data.** Name one with your program or your `cairn.toml` in it and the run is refused: a program that could rewrite those could change what it is allowed next time.
- **A name that somebody else chose** goes through a folder of the program's own: `Fs.In("notes").ReadText(name)` can't be led out of `notes`, whatever `name` says.
- **In a test** every path starts in a folder made for that test, with a copy of your `tests/files` in it. It needs no grant, and nothing it does there lasts.

[Chapter 7 of the specification](../spec/07-runtime.md#files) has the rest, and [the standard library](standard-library.md#stdfs) every call.

## What a program can't do yet

- **Watch a folder, start another program, or open a socket.** A few lines of JavaScript that the program binds and you hand over can. Say `host.mjs` is:

  ```js
  import { cpus } from "node:os";

  export const cores = () => cpus().length;
  ```

  Then the program declares what it uses of it:

  ```cairn
  uses Ffi;

  [Js("cores", module: "host")]
  extern Result<int, JsError> Cores() uses Ffi;

  Console.Print(Cores()?);
  ```

  and is run with `--module host=./host.mjs --grant Ffi`. That module is yours, and it can do whatever it likes: Cairn holds the program to what it exports, and nothing holds the module.
- **Run in a page or on an edge worker with files.** There are none there. Read them in TypeScript and pass the values in: `cairn build` writes `lines.mjs` with its types, and a `public` function of the program's is one of its `functions`. In a bundler, `import { Full } from "./lines.crn"` does the same ([the package's page](../npm/cairn-lang/README.md#in-a-bundler) says how).

## Without a project

One file needs no `cairn.toml`. The command says the same things:

```sh
npx --no-install cairn run --grant "Net(127.0.0.1:8431)" --secret BOOKS_KEY=127.0.0.1:8431 app.crn
```

`npx --no-install cairn run --help` explains each option. Everything a program can call is in [the standard library](standard-library.md), and [the language in one page](language.md) is the short way in from TypeScript or C#.
