# 0010: Platform targets, and native apps through an embedded runtime

- Status: accepted; native apps (Phase 13) left the plan with [0130](0130-phase-9-is-dolmen.md)
- Date: 2026-11-28

## Context

People will want Cairn apps on the browser, desktop, phones, TVs and watches. Cairn compiles to WebAssembly GC (decision 0003), which runs only where a host provides a Wasm GC engine: browsers and JavaScript runtimes today.

## Decision

| Platform | Route | When |
|---|---|---|
| Browser | Native target | v0.1 |
| Linux, macOS, Windows | Node, Deno or Bun; single executables through Deno or Bun; desktop windows through a Tauri or Electron shell | v0.1 |
| iOS, Android | Web app, or an app store app that wraps a web view (Capacitor) | v0.1 |
| iOS, Android, native | Cairn modules as libraries inside SwiftUI and Jetpack Compose apps, run by an embedded Wasm runtime | Phase 13 |
| Smart TVs | Web apps on Tizen, webOS and Android TV where the browser engine supports Wasm GC | v0.1, device-dependent |
| Apple TV | Not planned: tvOS has no web view, and Phase 13 doesn't target it | — |
| Smart watches | Not planned: no watch platform gives apps a Wasm GC engine | — |

**Native apps embed a runtime; there is no second compiler backend.** Phase 13 packages a Cairn module as a Swift package and an Android library. Each carries a small Wasm runtime and generated Swift and Kotlin bindings. The UI stays native. This is the model Kotlin Multiplatform uses for shared logic.

## Options considered for native apps

| Option | Cost | Outcome |
|---|---|---|
| A. Embed a Wasm runtime (Wasmtime, WAMR or similar) | Medium: bindings, packaging, host capabilities | Cairn logic in native apps; UI in Swift or Kotlin |
| B. A native compiler backend through LLVM | Very large: a second compiler to build and keep in step | Fully native binaries |
| C. Web view only | None | No native UI or deep platform APIs |

A wins. B is out of reach for a small team, and C is already available from v0.1.

## Risks

- **Wasm GC in embeddable runtimes is still maturing.** Phase 13 starts with a check of which runtime supports it fully.
- **iOS doesn't allow apps to generate machine code at run time (no JIT).** The runtime must interpret the module, or the module must be translated to C ahead of time and compiled into the app. Whether either path supports Wasm GC well enough needs checking before Phase 13 commits to one.
- If no embeddable runtime is ready, the fallback is a hidden web view that runs the module, at a cost in start-up time and memory.
