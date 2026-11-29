# 0005: Functions declare the capabilities they use

- Status: accepted (v0)
- Date: 2026-11-28

## Decision

A function that reaches outside the program says so with a `uses` clause:

```cairn
async Result<Order, NotFound> GetOrder(string id) uses Net { ... }
```

A function without a `uses` clause is pure: it can compute, allocate and call other pure functions, nothing else.

### Capabilities in v0

| Capability | Grants |
|---|---|
| `Net` | Outbound HTTP and WebSocket connections |
| `Llm` | Model calls through the host's configured providers. Separate from `Net`, so a host can allow model calls without allowing arbitrary network access |
| `Fs` | Reading and writing files (a directory on servers, OPFS in browsers) |
| `Env` | Environment variables and secrets |
| `Clock` | The current time |
| `Random` | Non-deterministic random numbers |
| `Dom` | The browser page |
| `Spawn` | Starting workers |
| `Ffi` | Calling untyped JavaScript through `JsValue`. This can do anything, so it is its own capability |

`Clock` and `Random` are capabilities so that record-and-replay is exact: a test that replays a run gets the same times and random numbers.

### Rules

1. **Checked by the compiler.** A call to a function that uses `Net` is an error unless the caller also declares `Net`.
2. **Lambdas infer** their capabilities from their bodies. **Function types carry them:** `Func<string, Task<Order>> uses Net`.
3. **The entry point declares the maximum** the program may use. A host that grants less refuses to load the program, with an error naming the missing capabilities. Failing at load time is preferred over failing mid-run.
4. **Enforced by the sandbox.** Capabilities become Wasm imports. A module whose entry point lacks `Net` doesn't import any network function, so it can't reach the network even if the compiler had a bug.
5. **Packages declare their capabilities** in the manifest. The lockfile records them, and an upgrade that adds one needs approval (0008).
6. **Tools report their capabilities** to the agent loop, so a host can require human approval before a model triggers a tool that uses `Net` or `Fs`.

## Why

- Running code that an AI agent wrote, or a dependency nobody reviewed, is normal now. A visible, compiler-checked list of what code can touch is the strongest protection a language can offer.
- WebAssembly already isolates modules; the `uses` clause makes that isolation readable in the source.

## Open

- **Scoped capabilities** such as `Net("api.example.com")` or `Fs("./data")`. Planned, syntax reserved, not in v0.
- **Capability polymorphism** (a higher-order function that uses whatever its argument uses). v0 requires the caller to name them.
