# cairn-lang

The [Cairn](https://cairnlang.ing) compiler as WebAssembly, for npm: check, build, run, format
and type Cairn programs with Node 22 or later.

```sh
npx cairn-lang check src/main.crn
npx cairn-lang build pricing.crn     # pricing.wasm, pricing.mjs and pricing.d.mts
npx cairn-lang run --grant Net app.crn
npx cairn-lang types pricing.crn     # pricing.crn.d.ts, for a bundler's import
npx cairn-lang test                  # every test of the project, each on a fresh instance
npx cairn-lang new edge my-worker    # a Cairn program on a Cloudflare Worker, ready to deploy
```

- **No dependencies, and nothing runs when it is installed.** The package is one WebAssembly
  file, the compiler the playground runs, and the small JavaScript that runs it.
- **The compiler reads no files of its own.** `cli.mjs` reads the project's folder and hands
  the compiler its text; it reads nothing outside the project it is pointed at.
- **What it builds is what the native `cairn` builds**, byte for byte, and what it says is
  what the native command says.
- **TypeScript**: `cairn build` writes `name.d.mts` beside the loader, so
  `const { functions } = await instantiate()` is typed, and each function checks what it is
  given as it is copied in.

## In a bundler

```js
// vite.config.js (or rollup.config.js)
import cairn from "cairn-lang/vite";
export default { plugins: [cairn({ grant: ["Net"], modules: ["canvas-confetti"] })] };
```

```ts
import { Price } from "./pricing.crn"; // ready when the import finishes
```

Importing a `.crn` file builds its project (or the file alone) and gives its `public`
functions. What the program may do is granted there and nowhere else: a program that uses a
capability the configuration doesn't grant, or binds a module it doesn't list, fails the
build, naming every chain of calls that needs it. `cairn types pricing.crn` writes the
`pricing.crn.d.ts` TypeScript reads the import's types from.

An npm package a project's bindings use is pinned in its `cairn.toml`, and npm installs it:

```toml
[modules]
"canvas-confetti" = { npm = "canvas-confetti", version = "1.9.3", integrity = "sha512-…" }
```

The version and integrity are what `package-lock.json` records. `check`, `run` and the
plugin refuse a project whose lock or `node_modules` disagree with the pin, or where the
package or anything it needs runs a script when installed: install with
`npm ci --ignore-scripts`.

Not in the package: `cairn lsp`, `cairn mcp` and `--release`, which
optimises with wasm-opt. The native `cairn`, from the
[releases](https://github.com/sanjay-bhat/cairn/releases), has them.
