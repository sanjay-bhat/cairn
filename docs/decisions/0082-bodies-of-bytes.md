# 0082: Bodies of bytes

- Status: accepted (v0); it builds what [0078](0078-http-requests-and-serving.md) names for bytes, and changes chapter 7's rule for a body that isn't UTF-8
- Date: 2026-12-14

## Context

Decision 0078 gave `Std.Http` four names for bytes, `Body.Bytes`, `Response.Bytes`, `request.Bytes()` and `response.Bytes()`, and put them off until streamed bodies, its second cut. None was built. A body was always text: the client read a response that wasn't text as "its bytes one character each", a stand-in for a `Bytes()` it didn't have, and could send none; a server could answer with none.

The server's side ran into a rule. Chapter 7 refused, before the handler, "a body that isn't UTF-8" with a `400`. A handler's `request.Bytes()` could then only ever be the UTF-8 of text: no image, no PDF, no audio, no file a model is to read. The rule was there so a handler never sees text that isn't text, and that much is worth keeping.

## Options

1. **The content type decides.** A body sent as text (any `text/` type, JSON, a URL-encoded form, or no type) must still be UTF-8, or it's a `400` as now. Any other type is kept as bytes for `request.Bytes()`. `request.Text()` of bytes reads what isn't UTF-8 as U+FFFD, as a browser's `text()` does, and `request.Json<T>()` of them is an `Err`.
2. **Every body is bytes, decoded when asked.** The `400` goes. Simplest to state, but a handler that reads `Text()` gets a garbled string where it used to get a refusal, and a check before the handler is gone.
3. **Keep the `400` for every body.** No uploads of bytes until a later decision.

## Decision

Chosen by the project's owner: the first.

- **A request's body is text or bytes, by its `Content-Type`.** Text is any `text/` type, `application/json` and any `+json`, `application/x-www-form-urlencoded`, or no type at all; it has to be UTF-8, or the request is refused with a `400` before the handler. Anything else, `multipart/form-data` among it, reaches the handler as the bytes sent.
- **`request.Bytes()` gives either as bytes**, the UTF-8 of text; **`request.Text()` gives either as text**, U+FFFD for each sequence of bytes that isn't UTF-8; **`request.Json<T>()`** wants `application/json` as before, and is an `Err` for bytes that aren't UTF-8.
- **`Response.Bytes(bytes, contentType:)`** answers with bytes, `application/octet-stream` unless said; **`Body.Bytes(bytes, contentType:)`** sends them.
- **A client's response is text when it says it is (or says nothing) and is UTF-8, and bytes otherwise.** `response.Bytes()` gives them as they came. `response.Text()` of bytes now reads them as the server's `request.Text()` does, U+FFFD for what isn't UTF-8, where it gave one character a byte; that stand-in was only there for want of `Bytes()`, and one rule for both sides is the one a model can keep.
- **A buffer given is copied, and a buffer given back is the caller's own.** `Body.Bytes` and `Response.Bytes` copy what they are handed, so a handler may change or free its buffer, or hold it under `using`, without reaching into what is sent; each call of `Bytes()` makes a new one. The cost is a copy the size of the body, which a body of at most 1 MiB (or 10 MB for a client) keeps in bounds.
- **A request of text carries no buffer.** The loader hands a body of bytes over only when the request says it has one, so the path every JSON request takes is the one the benchmark measured.

## Why

- **Uploads are what an AI service takes in**: a picture to describe, a recording to transcribe, a PDF to read. A server that can't take them makes the language a prototype's.
- **The content type is what the caller said the body is.** A client that sends `text/plain` and bytes that aren't UTF-8 has made a mistake, and a `400` says so before the handler runs; one that sends `image/png` has made none.
- **Forgiving `Text()`, strict `Json<T>()`.** Text read for a person or a log should never fail. JSON read for the program should never be guessed at.
- **Copies over shared buffers.** A buffer in Cairn can be freed by its owner, at a `using`'s end or by `Free()`. A body that kept the caller's would empty when the caller let go of it, between the handler's return and the bytes going out.

## Consequences

- `Std.Http` (`crates/cairn-compiler/src/std/http.crn`): `Body` and `Response` carry `Bytes? Raw`, `HttpResponse` too in place of its one-character-a-byte stand-in; `Request.Bytes()`, `HttpResponse.Bytes()`, `Body.Bytes`, `Response.Bytes`. A request with a body of bytes comes from the loader marked `2`, and its bytes are asked for apart (`cairn:serve`'s `bytes`).
- `Host.TextLossy(bytes)`, the loader's forgiving decoder, for the standard library's own files only.
- Chapter 7's limits say "a body sent as text that isn't UTF-8"; `docs/stdlib.md` lists the four names as built.
- Tests: `tests/host/serve-requests.mjs` sends bytes in and reads bytes back on every host that serves, and checks that text and JSON that aren't UTF-8 are still refused; `crates/cairn/tests/http_client.rs` sends bytes and reads them; `tests/corpus/run/http-bytes.crn` calls handlers directly.

## Open

- **Streamed bodies**, both ways (`Stream<Bytes>`, lines, server-sent events): 0078's second cut, which needs its own decision.
- **Reading back the bytes of a `Response` a handler made**, for a test. `Response.Bytes` is the name 0078 gave the constructor, and a type can't have a static and an instance member of one name; a test reads `Content` and `Header` today.
- **Serving forms**, parsing `multipart/form-data` into its parts, waits for the framework, as 0078 has it; until then such a body is bytes.
