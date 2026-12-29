# Research V, second report: a framework of Cairn's own for native apps?

Asked on 29 December 2026 of an independent agent: should Cairn get an app framework of its own, like .NET MAUI, for Android, iOS and Google TV, and if so when, and how small? Kept as it was handed back. Another agent [worked out the technical side](2026-12-29-native-apps.md), and neither saw the other's work. [Decision 0138](../decisions/0138-the-road-to-1-0.md) says what became of both.

---

**Verdict.** No: don't build an app framework for Cairn, and don't give it a phase. Put the shop on phone and TV as a web app plus a thin Android WebView app, then build the signed-in server a phone shop needs (Dolmen).

| Option | Gives | Gives up | When |
|---|---|---|---|
| (a) Web only | Phone home screens, free | A TV app | Now, for iPhone |
| (b) Plus thin app | The same room on TV and phones | Apple may refuse it | **Now**, installed directly; stores later |
| (c) Cairn inside Swift/Kotlin apps | Native screens, shared rules | Cairn's strings and waiting rebuilt without JavaScript; the room redrawn per platform | If an app team asks |
| (d) Drives native controls | MAUI's result | Years, then yearly upkeep; the room gains nothing | Never alone |
| (e) Draws everything | One look | Text input, accessibility and graphics all become yours | Never |
| (f) Join an existing one | Others maintain the controls | Cairn is a guest | **Later**, as screens sent as data |

## Why

**1. Funded teams struggle with this.**
- **MAUI:** its repository dates from May 2020 and its first release from [May 2022](https://dotnet.microsoft.com/en-us/platform/support/policy/maui), on top of Xamarin. GitHub lists 388 contributors (bots included) and 28 releases in the past year. Versions 10 and 11 each get 18 months' support.
- **Compose for iOS:** two years from alpha to [stable](https://blog.jetbrains.com/kotlin/2025/05/compose-multiplatform-1-8-0-released-compose-multiplatform-for-ios-is-stable-and-production-ready/), at JetBrains.
- **React Native:** Meta pledged [over $3 million plus engineers](https://engineering.fb.com/2025/10/07/open-source/introducing-the-react-foundation-the-new-home-for-react-react-native/) to React's foundation.
- **Tauri 2:** [over two years](https://v2.tauri.app/blog/tauri-20/), some contributors paid by a company. It uses WebViews, and still [admitted overpromising on mobile](https://v2.tauri.app/blog/tauri-2-0-0-release-candidate/).
- **Dioxus:** raised [$3.5M](https://runtimewire.com/article/cognition-dioxus-devin-runtime-jonathan-kelley) (secondary source) and is at 0.7 after almost six years. Its team [joined Cognition](https://cognition.com/blog/welcoming-dioxus) in September.
- **LiveView Native**, the closest parallel (one language's community): [archived](https://github.com/liveview-native/live_view_native) in February 2026, before 1.0.
- **Handed on or cut:** [Titanium](https://blog.axway.com/mobile-apps/changes-to-application-development-services), [NativeScript](https://blog.nativescript.org/the-next-chapter-for-nativescript-nstudio), [Ionic's paid products](https://ionic.io/blog/important-announcement-the-future-of-ionics-commercial-products) (Capacitor continues).
- **Small and alive:** [Skip](https://skip.dev/blog/skip-is-free) reached 1.0 in about 18 months without investors, by reusing Swift and SwiftUI. It dropped licence fees and now asks for sponsors. [Crux](https://redbadger.github.io/crux/) does (c) in Rust, still 0.x.

Agents make code cheap. They don't hold the remote, pass store review or absorb each year's SDK change (my inference).

**2. For this shop, "wrapper" is mostly a label.**
- The room is WebGL, so native controls could replace only the buttons, search box and slip.
- **Home-screen web app or WebView:** same picture. Differences to expect are start-up, keyboard and the Back button.
- **Native controls:** better text entry and screen-reader support, but the room must be rewritten.
- **Self-drawn:** looks like the WebView version, with more to build.
- **Apple** wants apps to go "beyond a repackaged website" ([4.2](https://developer.apple.com/app-store/review/guidelines/)). The shop has a case, not a guarantee.
- **Google's TV rules** [require WebView](https://developer.android.com/docs/quality-guidelines/tv-app-quality) for web content. Apps with native code must also [ship 64-bit](https://android-developers.googleblog.com/2025/08/64-bit-app-compatibility-for-google-tv-android-tv.html); a pure WebView app needn't.

**3. The framework doesn't serve Cairn's line; one small piece might.** Demand for screens a model writes is real. Google's [A2UI 1.0](https://developers.googleblog.com/en/a2ui-10-build-delightful-fast-reliable-agentic-experiences/) (November 2026) has SwiftUI and Compose renderers, currently at 0.9.1. But it sends data, not code, which already limits what a screen can reach. I found nobody asking for a language there. Running model-written code on iPhones is where Apple is strictest ([Replit, March](https://www.macrumors.com/2026/03/18/apple-blocks-updates-for-vibe-coding-apps/)). The version worth trying is a granted Cairn program that returns a typed A2UI screen, drawn by existing renderers.

**4. The order is wrong.** The shop's page is 2,426 lines of JavaScript against 1,105 of Cairn, so Cairn doesn't draw its own web page yet. Its public site has no model because a page can't hide a key, and neither can an app.

## Where it goes

Nowhere numbered. Try A2UI output as a small item after Dolmen. Reopen (c) after 1.0, when all of these hold:
- Cairn runs without JavaScript, and an outside app team asks (decision 0130's conditions).
- Two real applications repeat the same page code (0130's condition for UI).
- Somebody else shares the upkeep.

## First test

Box it at two days: a minimal WebView app holding the built site, installed over USB or network debugging ([no verification needed](https://developer.android.com/developer-verification/guides/faq)). The laptop has no `adb`, so Android's tools need installing, with the owner's yes.

**Pass:** on the TV, using only the remote, the module starts, the room holds 30 frames a second, and a film can be found, taken and put back. Arrows, Enter and Escape already work in the page; Back and reaching the buttons need work under every option.

**Stop rules:**
- **Module won't start** (it needs Chromium 119+): ship nothing native; use a plain page on the TV without Cairn in it.
- **Too slow:** draw one scene natively. Unless it is at least twice as fast, use the quiet page.
- **It passes:** use it for a month and list what a WebView plus one small plugin couldn't do. Fewer than three items closes the framework question.

## What the owner gets right and wrong

**Right:** Xamarin support [ended 1 May 2024](https://dotnet.microsoft.com/en-us/platform/support/policy/xamarin); MAUI succeeds it; a bare wrapper is a store risk.

**Wrong:**
- Xamarin wasn't a wrapper. It was the native-binding approach, so its end is a warning about building one.
- MAUI's [platform list](https://learn.microsoft.com/en-us/dotnet/maui/supported-platforms) names no Google TV.
- Stores aren't needed to use it at home. They cost [$99 a year](https://developer.apple.com/programs/enroll/) at Apple and [$25 once](https://support.google.com/googleplay/android-developer/answer/6112435?hl=en) at Google, where new personal accounts also need [12 testers for 14 days](https://support.google.com/googleplay/android-developer/answer/14151465?hl=en).

## Not found out

- This TV's WebView version and graphics speed; nothing was run on a device.
- Whether Apple would accept the shop.
- Paid headcount or yearly cost for any framework; contributor counts are a weak stand-in.
- Why LiveView Native was archived.
- Flutter: Google [confirmed 2024 layoffs](https://techcrunch.com/2024/05/01/google-lays-off-staff-from-flutter-dart-python-weeks-before-its-developer-conference/) without numbers.
