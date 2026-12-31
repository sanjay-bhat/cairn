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

A file of JavaScript that your package binds goes in its `[modules]`, and whoever uses it is told that Cairn can't hold it to anything ([the rules](../spec/03-permissions.md#packages)).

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
  .cairn/publish/slugs-0.1.0 is what others get, 19 KB packed:
    cairn.toml
    dist/slugs.d.mts
    dist/slugs.mjs
    dist/slugs.wasm
    package.json
    src/slugs.crn
Nothing was published: `--dry-run`.
```

It was built as somebody who uses it builds it, its tests were run, and what others get is in that folder. **Nothing else of yours goes out,** whatever lies about in the project: the list is what is sent, not what is left out. Write a `README.md`, and a `LICENSE` with the licence's text, and then:

```sh
cairn publish
```

It asks once, and npm does the rest, with its own question for your second factor. Cairn never sees your password or your token.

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
| Give an enum another case, or an interface another method without a body | `2.0.0` | `0.2.0` |
| Give a `[MayGrow]` enum another case | `1.1.0` | `0.1.1` |

What it can't see is a function that keeps its shape and does something else. That one is for you, and your tests.

**Asking for more is said to everybody.** If the next version wants the network and this one didn't, `cairn publish` tells you, and `cairn update` refuses it to each person who uses it until they say yes. Often a second package is kinder.

## 6. Take somebody else's

`shop` has the folder beside it. To have the one from npm, as anybody else would, the folder's line goes first:

```sh run in=shop
cairn remove slugs
```

```sh run in=shop
cairn add slugs@0.1.0
```

`cairn add slugs`, without the number, takes the newest version that is a week old. Packages that were stolen are mostly found out within days, and this way you aren't the one who finds out. Yours is minutes old, so the number has to say that you mean it.

It says what the package asks for before anything of it runs, and allows it none of that. `--allow "Net(api.example.com)"` does. It writes a line in `cairn.toml`, and `cairn.lock`, which has a hash of every file. Commit both. After a clone, and in CI, `cairn fetch` gets the same files or fails.

```sh run in=shop
cairn run
```

```text output
nine-lives-of-a-cat
```

`cairn update` moves to newer versions that fit, and leaves out one that wants more than before. `cairn remove slugs` takes it out. `cairn audit`, from npm, asks whether anybody has reported a flaw in what you use. [The rules](../spec/06-modules-and-packages.md#packages-from-the-registry) have the rest.

## 7. From TypeScript

The package has its built form in it, so `npm install slugs` works in a project that has never heard of Cairn:

```js file=web/main.mjs
import { instantiate } from "slugs";

const { functions } = await instantiate();
console.log(functions.Slug("Nine Lives of a Cat"));
```

What it needs is granted there, as for any Cairn module: `instantiate({ grant: ["Net(api.example.com)"] })`. A function whose types can't cross to JavaScript is left out, and `cairn publish` says so where that leaves nothing.

## 8. From CI

`cairn publish --yes` asks nobody. What follows `--` is npm's own: `cairn publish --yes -- --tag=next`. npm can take a release from GitHub Actions with no token anywhere ([its guide](https://docs.npmjs.com/trusted-publishers)), and shows which commit it was built from. For that it wants to know where your source is: `repository = "https://github.com/you/slugs"` in `cairn.toml`.
