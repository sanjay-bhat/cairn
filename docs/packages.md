# A package of your own, from an empty folder

Fifteen minutes. You will write a package, use it from a program beside it, publish it for everybody, change it without breaking anybody, and take somebody else's without trusting them.

You need Cairn and Node. `cairn` here is the native command. With [the npm package](your-own-program.md) it is `npx --no-install cairn`, and does the same.

## 1. Write one

A package is a project: a folder with a `cairn.toml`. Save this as `slugs/cairn.toml`, with a name of your own if you mean to publish it, since `slugs` can only be somebody's once:

```toml file=slugs/cairn.toml
[package]
name = "slugs"
version = "0.1.0"
description = "Titles as web addresses"
license = "MIT"
cairn = "0.2"
```

`license` is what others may do with it, by its [short name](https://spdx.org/licenses). `cairn` is the oldest Cairn it works with.

And this as `slugs/src/slugs.crn`:

```cairn file=slugs/src/slugs.crn
/// A title as a web address has it.
///
/// ```cairn
/// Assert.Equal(Slug("Hello World"), "hello-world");
/// ```
public string Slug(string title) => Dashed(title.ToLower());

string Dashed(string text) => text.Trim().Replace(" ", "-");
```

What is `public` is what others get. The rest is yours to change. The example in the comment is a test, and the first thing that a reader looks for:

```sh run in=slugs
cairn test
```

## 2. Use it from beside it

Nothing has to be published for that. A program names the folder:

```toml file=shop/cairn.toml
[package]
name = "shop"

[dependencies]
slugs = { path = "../slugs" }
```

```cairn file=shop/src/main.crn
using Slugs;

Console.Print(Slug("Nine Lives of a Cat"));
```

```sh run in=shop
cairn run
```

```text output
nine-lives-of-a-cat
```

`Slugs` is the package's name as a namespace. `@acme/web-pages` would be `Acme.WebPages`.

## 3. What it may do

`slugs` works on text, and says so by saying nothing. One that calls a web service says it in each function that does:

```cairn
public async Result<string, HttpError> Rates(string day) uses Net => ...
```

Whoever uses it has to allow that, in the line that names it: `rates = { version = "0.1.0", uses = ["Net(api.example.com)"] }`. **The run holds the package to that address,** and you to what you said you need. So ask for little. If some of your functions read and others spend money, give each a permission of its own, and people can allow the first without the second:

```cairn
public capability Rates.Read : Net;
```

All of a package's own permissions are of one kind: with `Rates.Read : Net` there can be a `Rates.Send : Net`, and no `Rates.Keep : Fs`. For files, that one says `uses Fs`.

A file of JavaScript that your package binds goes in its `[modules]`, and whoever uses it is told that Cairn can't hold it to anything ([the rules](../spec/03-permissions.md#packages)).

If it asks a model by name, as in `Llm.Text(question, model: "fast")`, your `[llm.fast]` is yours: whoever uses the package writes their own, with their key, and `cairn add` tells them.

## 4. Publish it

It goes to [npm](https://www.npmjs.com), where JavaScript's packages are. You need an account there, with a second factor, and then once on this machine:

```sh
npm login
```

Look first. This does everything but publish:

```sh run in=slugs
cairn publish --dry-run
```

```text output
slugs 0.1.0, its first version.
  It asks for nothing.
  Its tests pass: 1.
  It has no README.md, which is what npm shows of it.
  It has no LICENSE, the file with its licence's text. Most licences want that to come along.
  .cairn/publish/slugs-0.1.0 is what others get, 19 KB packed:
    cairn.toml
    dist/slugs.d.mts
    dist/slugs.mjs
    dist/slugs.wasm
    package.json
    src/slugs.crn
Nothing was published: `--dry-run`.
```

It was built as somebody who uses it builds it, its tests were run, and what others get is in that folder. **Nothing else of yours goes out,** whatever lies about in the project: the list is what is sent, not what is left out. (`cairn.toml` goes whole, with its comments and its `[run]`, and is the one file to read again.) Write those two files, and then:

```sh
cairn publish
```

It asks once, and npm does the rest, with its own question for your second factor. Cairn never sees your password or your token.

If npm says `ENEEDAUTH`, it found no sign-in. `npm login` leaves one in your home folder. An `.npmrc` in the project is read only where a `package.json` is beside it, which a Cairn project needn't have.

**A version is for ever.** It can't be changed, and after three days it can hardly be taken back.

## 5. Change it without breaking anybody

You add a function. This goes at the end of `slugs/src/slugs.crn`:

```cairn append=slugs/src/slugs.crn

/// Where a page is, in its part of the site.
public string Path(string part, string title) => $"/{Slug(part)}/{Slug(title)}";
```

Write `version = "0.1.1"` in its `cairn.toml`, and `cairn publish` says what is new: `` New: `string Path(string part, string title)` ``.

Then you think again, and have `Slug` take what goes between the words. Everybody's `Slug(title)` stops building. `cairn publish` compares what you offer with the last version, and won't let that out as a small change:

```text
error: `slugs` 0.1.2 has to be 0.2.0 or later, since 0.1.1 is out and this can break whoever uses it:
  - `string Slug(string title)` is now `string Slug(string title, string between)`
```

Whoever has `version = "0.1.1"` gets no `0.2.0` until they ask for it. So a number is a promise, and this is what it costs to break one:

| You | From `1.0.0` on | Before it |
|---|---|---|
| Change what a function does inside, or what isn't `public` | `1.0.1` | `0.1.1` |
| Offer something more: a function, a type, a `public` method | `1.1.0` | `0.1.1` |
| Take something away, or change its parameters, its result or what it `uses` | `2.0.0` | `0.2.0` |
| Put a function or a list in a type whose values people compare or use as keys, `opaque` or not | `2.0.0` | `0.2.0` |
| Ask for a permission that it didn't ask for, or bring new JavaScript | `2.0.0` | `0.2.0` |
| Give an enum another case or `[MayGrow]`, or an interface another method without a body | `2.0.0` | `0.2.0` |
| Give a `[MayGrow]` enum another case | `1.1.0` | `0.1.1` |

What it can't see is a function that keeps its shape and does something else. That one is for you, and your tests. It does tell you when a constant isn't what it was: `` To know: `Most` is 20000 now, and was 30000 ``. So it does for a parameter that is left out, a name in JSON, the order of an enum's cases, and a method with a body that an interface gained.

**Asking for more breaks people, too.** If this version wants the network and the last one didn't, everybody who uses it has to allow that first, and from TypeScript the package doesn't start until they do. So it needs a number that nobody gets without asking. Often a second package is kinder.

## 6. Take somebody else's

`shop` has the folder beside it. To have the one from npm, as anybody else would, the folder's line goes first:

```sh run in=shop
cairn remove slugs
```

```sh run in=shop
cairn add slugs@0.1.0
```

`cairn add slugs`, without the number, takes the newest version that is a week old. Packages that were stolen are mostly found out within days, and this way you aren't the one who finds out. Yours is minutes old, so the number has to say that you mean it.

It says who published the package, where to read it, and what it asks for, before anything of it runs. It allows none of that. `--allow "Net(api.example.com)"` does, now or later. Name the address: `Net` alone is every server there is. It writes a line in `cairn.toml`, and `cairn.lock`, which has a hash of every file. Commit both. After a clone, and in CI, `cairn fetch` gets the same files or fails.

```sh run in=shop
cairn run
```

```text output
nine-lives-of-a-cat
```

**What you never have to allow:** a package can always print, stop your program with a panic, and take its time and its memory. It can give you a wrong answer, too. Its line keeps it from your network, your files, your settings and your database, not from being bad.

`cairn update` moves to newer versions that fit, says what is new in each, and leaves out one that wants more than before. `cairn remove slugs` takes it out. `cairn audit`, from npm, asks whether anybody has reported a flaw in what you use, and says whether your code calls it, and from where. [The rules](../spec/06-modules-and-packages.md#packages-from-the-registry) have the rest.

## 7. From TypeScript

The package has its built form in it, so `npm install slugs` works in a project that has never heard of Cairn:

```js file=web/main.mjs
import { instantiate } from "slugs";

const { functions } = await instantiate();
console.log(functions.Slug("Nine Lives of a Cat"));
```

What it needs is granted there, as for any Cairn module: `instantiate({ grant: ["Net(api.example.com)"] })`. That is all the package asks for, up front, and it doesn't start with less, even for somebody who only calls the function that needs nothing. (In a Cairn program the rest works without.) If yours has one function that needs the network, say so in its README, with the line to write.

A function whose types can't cross to JavaScript is left out, and so are constants. `cairn publish` names them.

## 8. From CI

`cairn publish --yes` asks nobody. What follows `--` is npm's own: `cairn publish --yes -- --tag=next`. npm can take a release from GitHub Actions with no token anywhere ([its guide](https://docs.npmjs.com/trusted-publishers)), and shows which commit it was built from. For that it wants to know where your source is: `repository = "https://github.com/you/slugs"` in `cairn.toml`.
