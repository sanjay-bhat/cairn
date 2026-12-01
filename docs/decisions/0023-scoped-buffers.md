# 0023: Buffers are freed at the end of their block when they can be, and views stay put

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Decision 0022 shipped with three limits, all found on the first day:

1. **Release wasn't prompt.** The collector frees a buffer's memory, but a host's finalizers run only between tasks, so a loop that made buffers without returning to the host released none of them. The only cure was remembering `Free()`.
2. **A JavaScript view went stale** whenever a later buffer grew the memory, because growing replaced the `ArrayBuffer` under it.
3. **Blocks were powers of two**, so a 513 MB buffer took 1 GB, and nothing could be larger than 1 GB.

## Decision

**1. A buffer is freed when its block ends, wherever the compiler can know that's safe.**

- **By itself.** When a `let` makes a new buffer (`Bytes(n)`, `Buffer<T>(n)`, a string's `ToBytes()`, a list's `ToBuffer()`, a slice of a buffer) and the block only ever indexes it, reads its length, calls its own methods, loops over it, compares it or prints it, the compiler frees it at the end of the block. Nothing is written, and nothing can tell: the buffer was unreachable anyway.
- **By `using`.** A buffer that's passed to a function, stored or captured might live on, so the compiler leaves it to the collector. `using` says it doesn't:

  ```csharp
  using let pixels = Bytes(width * height * 4);   // freed when this block ends
  Render(pixels);

  using (let scratch = Buffer<double>(n)) {       // or with a block of its own
      Solve(scratch);
  }
  ```

  If something did keep the buffer, it finds it freed: empty, and a panic to index (decision 0022). `using` is only for buffers, one plain name at a time, inside a function (error C0237).

Either way the buffer is freed on every way out of the block: its end, `return`, `break`, `continue` and `?`. A panic ends the program, so there's nothing to free. The collector still releases everything else.

**2. A view stays attached when the memory grows**, in an engine where WebAssembly memory can be a resizable buffer: `view` builds its typed array on that. Where the engine can't yet, `view` behaves as before, and the loader has `live(exports, buffer)`, a handle whose `array` is always a typed array over what the buffer holds now: rebuilt when the memory has moved, and empty once the buffer is freed. `viewsAreStable(exports)` says which engine this is.

**3. A block over 64 KB is its exact size, rounded up to a page**, and the freed ones are kept in address order and joined to their neighbours, so large blocks come back together. Smaller blocks are still powers of two. A buffer can be up to just under 4 GB, which is all a 32-bit memory holds.

## Why

- **Freeing by scope is the only prompt release there is.** Finalizers can't run inside a loop, and reference counting would cost every assignment. Scope is what C#'s `using`, Rust's drop and C++'s destructors all use.
- **The compiler does it where it can** because the best rule to remember is none. The analysis is deliberately simple: it looks at how the name is used in its own block, and anything it can't see through (a call, a store, a lambda) means "not sure", which means the collector. It also has to know the buffer is new, so it goes by types, not names: a string's `ToBytes()` makes one, while a user's own `ToBytes()` may hand back a buffer it still holds, and that one is left alone.
- **`using` for the rest** because C# programmers and coding agents already write it, and because a wrong `using` is safe here: a freed buffer panics, it doesn't corrupt.
- **Resizable memory over reserving memory up front.** Reserving only makes detaching rarer and costs every page that loads the module; a resizable buffer removes the cause.

## Consequences

- A module's memory now declares its maximum (4 GB), which resizable buffers need. It reserves address space, not memory.
- The allocator's large-block list is searched first-fit, which is linear in the number of freed large blocks.
- A `using` buffer returned from its block is returned freed. The checker doesn't warn yet.

## Open

- A warning for a `using` buffer that's returned or stored.
- Seeing through calls: a function that only reads its buffer argument doesn't let it escape, so its caller's buffer could be freed without `using`.
- Buffers past 4 GB, with 64-bit memory.
