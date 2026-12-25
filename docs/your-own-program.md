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
cairn = "0.1"

[run]
grant = ["Net(127.0.0.1:8431)"]

[run.secrets]
BOOKS_KEY = "127.0.0.1:8431"
```

`cairn` is the oldest Cairn the project works with ([what v0.1 promises](promises.md)). `BOOKS_KEY` is the name of an environment variable. The key's text is never written here. It goes in the header `Authorization`; for another one, write `"127.0.0.1:8431 in x-api-key"`, and send it with `Auth.Header("x-api-key", key)`. A secret listed here needs no grant of its own, though the program still says `uses Env`.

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
    Console.Print($"{order.Status} {order.Text()}");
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

A test is never given a key, and reaches the network only if it says `[Allow(Net)]` and you run `cairn test --grant Net`. Give a function that takes a `Secret<string>` one made with `Secret.Of("anything")`. In a file on its own, with no `cairn.toml`, the program's own statements run before each test, so a program that needs a key fails its tests there: keep the two apart, as here.

## What a program can't do yet

**No files, no command-line arguments, no standard input.** Cairn has nothing of its own for them, and v0.1 won't get it. (A database it does have: [a program that remembers](database.md).) What does for now:

- **Read it in TypeScript, and pass the values in.** The Cairn part then needs no permission at all, and is tested with no file in sight. It suits anything that already has a TypeScript or JavaScript side. Say `lines.crn` is:

  ```cairn
  /// How many of `lines` say something.
  public int Full(List<string> lines) => lines.CountWhere(l => !l.Trim().IsEmpty);
  ```

  Then Node reads the file, or the client of a database that isn't SQLite reads its rows, and Cairn is handed the result. (Node takes the file below as it is once `package.json` says `"type": "module"`: `npm pkg set type=module`.)

  ```ts
  import { readFileSync } from "node:fs";
  import { instantiate } from "./lines.mjs"; // `cairn build lines.crn` wrote it, with its types

  const { functions } = await instantiate();
  console.log(functions.Full(readFileSync("notes.txt", "utf8").split("\n")));
  ```

  Where the functions read a top-level `let` of the program's, run its statements first: `const { functions, call } = await instantiate(); await call("main");`. A function that needs one refuses until then.

  In a bundler, `import { Full } from "./lines.crn"` does the same ([the package's page](../npm/cairn-lang/README.md#in-a-bundler) says how).
- **A setting in place of an argument:** `Env.Get("NOTES")?` with `--grant "Env(NOTES)"`, run as `NOTES=notes.txt npx --no-install cairn run ...`.
- **A few lines of JavaScript** that the program binds and you hand over. Say `files.mjs` is:

  ```js
  import { readFileSync } from "node:fs";

  export const readText = (path) => readFileSync(path, "utf8");
  export const standardInput = () => readFileSync(0, "utf8");
  ```

  Then the program declares what it uses of it:

  ```cairn
  uses Ffi;

  [Js("readText", module: "files")]
  extern Result<string, JsError> ReadText(string path) uses Ffi;

  Console.Print((ReadText("notes.txt")?).Split("\n").Count);
  ```

  and is run with `--module files=./files.mjs --grant Ffi`. That module is yours, and it reads what *it* allows: this one reads any file you can. Give a program you didn't write one that names the file itself.

## Without a project

One file needs no `cairn.toml`. The command says the same things:

```sh
npx --no-install cairn run --grant "Net(127.0.0.1:8431)" --secret BOOKS_KEY=127.0.0.1:8431 app.crn
```

`npx --no-install cairn run --help` explains each option. Everything a program can call is in [the standard library](standard-library.md), and [the language in one page](language.md) is the short way in from TypeScript or C#.
