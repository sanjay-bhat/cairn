# 0022: `Bytes` and `Buffer<T>`: their members, and how their memory is released

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Decision 0003 set aside a second kind of memory: `Buffer<T>` and `Bytes` live in the module's linear memory, so JavaScript can see them as typed arrays, WebGPU can take them, and a Rust library compiled to Wasm can work on them, all without a copy. It left three things open: what the types can do, who gives the memory back (the garbage collector doesn't manage linear memory), and how the host reaches the numbers.

## Options for releasing the memory

| Option | Why not |
|---|---|
| **Automatic, with `Free()` to release early** | Chosen |
| Automatic only | A program that makes many large buffers in one go can't hand memory back until the collector gets round to it |
| `Free()` only, as in C | A forgotten `Free()` leaks for the life of the program, and it's the mistake both people and coding agents make |

## Decision

**`Buffer<T>`** is a fixed number of `T`s in linear memory, where `T` is `byte`, `int`, `long`, `float` or `double`. **`Bytes`** is `Buffer<byte>`. A buffer is held by reference, like a list.

| Member | Result | Notes |
|---|---|---|
| `Bytes(n)`, `Buffer<T>(n)` | | `n` zeros. A buffer can't grow |
| `Count`, `IsEmpty` | `int`, `bool` | |
| `buf[i]`, `buf[i] = x` | `T` | Panics when `i` is out of range |
| `buf[a..b]`, `Slice(a..b)` | `Buffer<T>` | A copy, not a view |
| `Fill(x)` | `void` | |
| `CopyFrom(other)` | `void` | Copies `other` to the start; panics if it's longer |
| `ToList()`, `list.ToBuffer()` | `List<T>`, `Buffer<T>` | Copies |
| `text.ToBytes()` | `Bytes` | The string's UTF-8 |
| `bytes.ToText()` | `string?` | `None` if the bytes aren't UTF-8 |
| `Free()` | `void` | See below |

`foreach` goes over a buffer in order. Two buffers are `==` when they hold the same numbers, and they print as `Bytes[1, 2]` and `Buffer[1.5, 2]`.

**Releasing.** A buffer's memory is given back when the collector drops the last reference to it, like any other Cairn value. `buf.Free()` gives it back now. A freed buffer is empty: its `Count` is 0, a loop over it does nothing, and indexing it panics with "this buffer was freed". Calling `Free()` twice does nothing the second time.

**The host's side.** The loader exports two functions beside `instantiate`:

```js
import { instantiate, view, newBytes } from "./program.mjs";
const { exports } = await instantiate();

const pixels = exports.Render(640, 480);     // a public Cairn function returning Bytes
const bytes = view(exports, pixels);         // a Uint8Array on the same memory: no copy
bytes[0] = 255;                              // Cairn sees the change

const input = newBytes(exports, 1024);       // a Cairn Bytes made from JavaScript
view(exports, input).set(data);
exports.Process(input);
```

`view` gives a `Uint8Array`, `Int32Array`, `BigInt64Array`, `Float32Array` or `Float64Array`, by the buffer's element type. Two rules for the host:

- **A view is good until Cairn code runs again.** A new buffer can grow the memory, which detaches every earlier view, so take a fresh one after each call.
- **Keep the view itself.** The view holds its buffer alive; its `.buffer` or a `subarray` of it doesn't, and once the buffer is collected its memory is reused.

Each element type is its own Wasm type, so the engine refuses a `Bytes` passed where a `Buffer<double>` is wanted (a `TypeError` in JavaScript). Text goes through strict UTF-8 in both directions: a byte-order mark is kept as a character, and a lone surrogate in a string becomes U+FFFD in `ToBytes()`.

## Why

- **Automatic by default** because Cairn has no other value that needs freeing, and "remember to free it" is the rule most easily forgotten. The loader registers each buffer with a `FinalizationRegistry`, which every host Cairn targets has.
- **`Free()` as well** because the collector doesn't know how large a buffer is: a 100 MB buffer looks like a 12-byte object to it, so it's in no hurry. And a host's finalizers only run between tasks, so a loop that makes buffers without returning to the host can't release any except by `Free()`.
- **Freeing is safe.** A freed buffer has length 0, so every access fails its bounds check. There's no dangling pointer to read through.
- **Fixed length**, so a buffer's address never changes while it lives: what the host is looking at stays put. A growable byte list is a `List<byte>`.
- **A slice is a copy** for the same reason lists do it, and because a view into another buffer would outlive `Free()` on the original.

## Consequences

- A module that uses buffers has a linear memory and a small allocator in it: blocks are powers of two, 16 bytes and up, with a free list per size. That wastes up to half a block, and a buffer can't be larger than 1 GB.
- When release happens isn't promised. A program that needs a bound on its memory calls `Free()`.
- `Bytes[1, 2]` doesn't print as code that makes it (there's no literal), the same gap `Set` and `Deque` have.

## Open

- A view of part of a buffer without a copy, for parsers that walk large inputs.
- Reading and writing other number types at a byte offset (`bytes.ReadInt(at)`), for binary formats.
- How a host other than JavaScript releases buffers and reaches them (Phase 4, with Wasmtime).
