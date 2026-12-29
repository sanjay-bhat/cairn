# Research V: what native apps on phones and Google TV would take

Asked on 29 December 2026 of an independent agent: what would it take for programs in Cairn to be native apps, with native screens and no web page, on Android phones, iPhones and Google TV? Kept as it was handed back, without its last line, which named folders on the maintainer's machine. A second agent [judged whether Cairn should have a framework for it](2026-12-29-native-apps-framework.md), and neither saw the other's work. [Decision 0138](../decisions/0138-the-road-to-1-0.md) says what became of both.

---

**Bottom line:** native screens around a Cairn program are reachable on all three. A MAUI-like framework isn't, for one maintainer. The iPhone needs one test on a real device before anything is built.

## Verdict per platform

- **Android phone: yes.** Google's JavaScriptEngine library runs WebAssembly [without a web view](https://developer.android.com/develop/ui/views/layout/webapps/jsengine) (Android 8+). It uses the installed WebView's V8. Chrome has had GC since 119 and promise integration since 137.
- **Google TV: probably, same route.** Android 11 TVs must include [WebView](https://source.android.com/docs/compatibility/11/android-11-cdd), and Chromium still supports Android 10+. Unknown: the version on this TV. It needs 119 or later (Settings > Apps > Android System WebView).
- **iPhone: likely from iOS 26, unproven.**
  - In 2023 an Apple engineer said WebAssembly had [never run in an app's JavaScriptCore](https://bugs.webkit.org/show_bug.cgi?id=265151), because it needed the JIT.
  - WebKit has since built a JIT-free mode. In its [Safari 26 branch](https://github.com/WebKit/WebKit/blob/safari-7622-branch/Source/JavaScriptCore/runtime/Options.cpp), WebAssembly stays on without the JIT, and the interpreter has the GC instructions.
  - An [iOS 27 report](https://bugs.webkit.org/show_bug.cgi?id=324968) (September 2026) shows it running that way on a phone, in Safari.
  - I found no Apple page promising it to apps.

## Options

| Runs on | Drawn by | User sees | Missing | Main risk |
|---|---|---|---|---|
| **1. JavaScriptEngine / JavaScriptCore** | Hand-written SwiftUI, Compose, Compose for TV | Native controls | Plain-script loader, two host libraries | iPhone support and speed |
| 2. Same | Cairn describes the screen as data; a small native renderer draws it | Native controls | `Std.Ui`, three renderers | Growing into a framework |
| 3. Embedded V8 (Android), JavaScriptCore (iPhone) | Generated bindings, as MAUI | Native controls | Callbacks the host keeps, object lifetimes, header importers | Size and upkeep |
| 4. Runtime without JavaScript | As 1 or 2 | Native controls | 42 host functions rewritten; a new `await` | Young runtimes |
| 5. Any | Draws everything itself | Lookalikes | Graphics, text, input, accessibility | Largest of all |

**Why 3 is hard**
- JavaScriptEngine runs in another process and passes only text and bytes, so Cairn couldn't call a control directly.
- Embedding V8 instead is heavy: Javet's Android package is 104 MB for all processors.
- V8's build file allows JIT-free WebAssembly on Apple TV, not iPhone.
- SwiftUI and Compose are built by the Swift and Kotlin compilers, so they need hand-written adapters (my judgement).

**Runtimes for 4**

| Runtime | State |
|---|---|
| [Chasm](https://github.com/CharlieTap/chasm) | GC and exceptions, Android and iOS; essentially one author. Best candidate |
| [Wasmtime](https://docs.wasmtime.dev/stability-tiers.html) | GC since version 47 (July 2026). iOS and Android are Tier 3, without CI. Its interpreter is [about 10× slower](https://docs.wasmtime.dev/examples-pulley.html) than native |
| WAMR | GC off by default and incomplete; old-style exceptions only. About 59 KB on a microcontroller |
| wasmi, WasmKit | No GC |
| Wasmer | No GC listed |
| wasm2c (translation to C) | No GC listed |
| Hermes | WebAssembly 1.0 only, ["not yet ready for production"](https://tmikov.blogspot.com/2026/02/webassembly-comes-to-hermes_01829874520.html) (February 2026) |
| QuickJS | No WebAssembly |

iOS's no-JIT rule means interpreters are allowed, and native code must be compiled into the app beforehand.

## How others draw

- **MAUI:** [handlers](https://learn.microsoft.com/en-us/dotnet/maui/user-interface/handlers/) map shared controls to native views.
- **React Native:** builds a tree and mounts native views; TV is a separate fork.
- **NativeScript:** JavaScript calls platform APIs through generated bindings.
- **Kotlin Multiplatform:** shares logic; screens can stay native. This is option 1.
- **Compose Multiplatform:** Jetpack Compose on Android, draws itself on iOS.
- **Flutter:** draws everything.

## MAUI itself

- The Xamarin date is right: [1 May 2024](https://dotnet.microsoft.com/en-us/platform/support/policy/xamarin). "Same native bindings" is right for Android and iOS; Windows uses WinUI 3.
- MAUI 11 shipped on [10 November 2026](https://dotnet.microsoft.com/en-us/platform/support/policy/maui).
- Its [platform list](https://learn.microsoft.com/en-us/dotnet/maui/supported-platforms) has no Android TV, tvOS or browser. In 2021 a maintainer said TV apps can work but [nothing is optimised for them](https://github.com/dotnet/maui/issues/1401). The [remote-control request](https://github.com/dotnet/maui/issues/12318) has been open since 2022.
- **So the named model doesn't officially cover their TV either.**

## What Google TV adds

- [A TV launcher entry](https://developer.android.com/training/tv/get-started/create), a 320×180 banner, and touchscreen marked not required.
- [Everything reachable by remote](https://developer.android.com/docs/quality-guidelines/tv-app-quality), with visible focus. Compose for TV (1.1.0) helps and needs Android 5+.
- At most [280 MB](https://developer.android.com/training/tv/playback/memory) in total on 1 GB sets.
- For the Play store, any native code in both 32- and 64-bit since August 2026. Option 1 adds none of its own.

## First step: option 1, film lookup only

**Cairn already has** the logic, a 69 KB module with no `await`, and functions that take text and return JSON.

I ran that module in a bare V8 context. It worked once the loader's module syntax was removed and `TextEncoder`, `TextDecoder` and a random source were supplied.

Sizes, with the loader change as 1:

| Work | Size |
|---|---|
| Test on a real iPhone; read the TV's WebView version | under 1, **do first** |
| Loader as a plain script | 1 |
| Android host library | 2 |
| iPhone host library | 2 |
| Phone screens, Compose and SwiftUI | 2 each |
| TV screens with focus | 3 |
| Builds, signing, CI | 2, then ongoing |

- The screens would be Swift and Kotlin, not Cairn. Option 2 changes that, at roughly 15 more.
- It would look like the quiet page. The WebGL room is a separate rewrite for each platform.

**The full MAUI-like thing** adds dozens of controls on each platform, layout, navigation, text input, accessibility, device APIs, tooling and yearly OS updates. That is over 100 on this scale, and it never ends.

## What would kill it

1. **iPhone.** WebAssembly in apps is undocumented and slow. That report measured interpreted code 4–60× slower. A title lookup takes about 60 ms on this laptop, so perhaps 0.3–4 seconds on a phone (estimate). Precomputing would help.
2. **The TV.** Its WebView version and slower processor are outside the project's control.
3. **Upkeep.** Three platforms change every year, for one person.
4. **Demand.** Decision 0130's condition, a host without JavaScript and an app team asking, isn't met.

## Not confirmed

- WebAssembly in an app's JavaScriptCore on a real iPhone.
- JavaScriptEngine on any Android 11 TV, or this TV's memory and WebView version.
- Google's JavaScriptEngine page doesn't mention GC or promise integration. I infer both from V8's source, where they are always on.
- Speed on any phone or TV.
- Store costs: Google Play is $25 once. Apple's yearly fee I didn't verify. Installing on their own TV by `adb` needs no store.
