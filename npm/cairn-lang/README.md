# cairn-lang

The [Cairn](https://cairnlang.ing) compiler as WebAssembly, for npm: check, build, run, format
and type Cairn programs with Node 22 or later.

```sh
npx cairn-lang check src/main.crn
npx cairn-lang build pricing.crn     # pricing.wasm, pricing.mjs and pricing.d.mts
npx cairn-lang run --grant Net app.crn
npx cairn-lang types pricing.crn     # pricing.crn.d.ts, for a bundler's import
npx cairn-lang test                  # every test of the project, each on a fresh instance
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

Not in the package: `cairn lsp`, `cairn mcp` and `--release`, which
optimises with wasm-opt. The native `cairn`, from the
[releases](https://github.com/sanjay-bhat/cairn/releases), has them.
