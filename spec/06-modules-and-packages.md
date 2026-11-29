# 6. Modules and packages

Status: v0 draft. Packaging decisions are in [decision 0008](../docs/decisions/0008-packages.md).

## Modules and namespaces

- A file is a module. A directory is a namespace, named after the directory in `PascalCase`: `src/orders/lookup.crn` is in namespace `Orders`.
- Everything in a package can see everything else in the package. `public` exports a declaration from the package.
- `using` brings a namespace into scope:

  ```cairn
  using Std.Json;
  using Acme.Orders;
  ```

- Names are resolved in this order: the current namespace, then `using` namespaces in order, then `Std`. An ambiguous name is an error that lists the candidates.

## A package

```text
acme-support/
  cairn.toml        # manifest
  cairn.lock        # written by the tool
  src/
    main.crn      # entry point, for programs
    orders/
      lookup.crn
  tests/
  evals/
  cassettes/
```

```toml
[package]
name = "acme-support"
version = "0.3.0"
uses = ["Net", "Llm"]     # capabilities the public API may use

[dependencies]
retry = "github.com/acme/cairn-retry@v1.2.0"

[llm]
default = "anthropic/claude-sonnet-5-5"
```

## Dependencies

- `cairn add github.com/acme/cairn-retry@v1.2` fetches the tagged commit and adds it to the manifest.
- `cairn.lock` pins every dependency, direct or not, to a commit hash and records its capabilities.
- `cairn update` moves to newer compatible tags. If a dependency now declares a capability it didn't before, the update stops and shows the change; `cairn update --approve retry` accepts it.
- Packages are compiled from source by the consuming project. Two versions of the same package in one program are not allowed in v0; the resolver picks one compatible version or reports the conflict.

## Publishing

- `cairn publish` checks that the package builds, its tests pass and its declared capabilities match its code, then creates a git tag.
- `cairn publish --npm` also builds an npm package: the compiled Wasm module, JS glue code and `.d.ts` types for the public API.
