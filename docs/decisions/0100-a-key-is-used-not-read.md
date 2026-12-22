# 0100: a program uses a key without reading it, and reaches only the hosts it was granted

- Status: accepted (v0); steps 1 to 5 built 2026-12-22, in [Phase 5's third milestone](../phase-5.md)
- Date: 2026-12-22

## Context

A key in a Cairn program today is a `string`. Tried on the day: one held in an opaque record shows whole when it is printed, in a list, an option, an enum's case, an interpolation, a log's message and a printed `Request`. Only JSON refuses it. And `Net` is granted whole: a program that may call one service may call any.

[Decision 0033](0033-roadmap-after-phase-3.md) designed `Secret<T>`, which prints as `Secret(***)`. The maintainer was asked whether that is enough, or whether a program should be unable to read a key at all, and answered with HashiCorp's stolen secrets of 5 December 2026: a script printed them as hex, and the log's masking, which looks for the text it knows, let them through. **Hiding a key where it is printed stops an accident, not a program that means to leak it.** Cairn runs programs a model wrote.

## Options

1. **A key is text that prints as `***`.** `key.Text` gives it to any code that asks.
2. **The program never holds a key.** The host adds it to requests it recognises.
3. **The program holds a key it can use and can't read.** It says where in a request the key goes; reading one is a permission of its own.

## Decision

The third.

### A key

- **The host names each key, and the hosts it may go to:**

  ```toml
  [run]
  grant = ["Net(api.stripe.com)"]

  [run.secrets]
  STRIPE_KEY = "api.stripe.com"
  ```

- **The program asks for it by name and says how it is sent:**

  ```text
  let key = Env.Secret("STRIPE_KEY")?;                       // a Secret<string>
  let made = await Http.Post(url, body, auth: Auth.Bearer(key));
  ```

- **The key's text stays with the host.** What the program holds stands for it, and the host puts the text in as the request leaves. It goes only to the hosts named for it, over `https` (or to this machine, when that is named), and not on to another host in a redirect.
- **It goes in `Authorization`,** as `Bearer` or `Basic`. Another header, such as `x-api-key`, has to be named beside the host: a server may show or store a header of the program's choosing. Never in a URL or a body.
- **`Secret<T>` shows as `Secret(***)`** wherever a value becomes text, inside any other value too. A log line can't take one directly, it has no JSON, and `==` on one is an error.
- **`key.Reveal()` gives the text, and needs the capability `Reveal`.** No other capability covers it, so a grant says it in so many words, and `cairn why Reveal` names each place.
- **`Env.Get("PORT")` reads an ordinary setting,** and needs `Env(PORT)`. Asked for a name listed as a secret, it refuses: otherwise it would be the way round all of this.

### The network

- **A grant names hosts:** `Net(api.stripe.com)`, `Net(*.example.com)`, `Net(localhost:8080)`. The program still says `uses Net`: which hosts is the host's to say ([decision 0016](0016-ai-first-tooling.md)). Every redirect is held to the same list.
- **`Net` alone means any public host.** This machine, private networks and cloud metadata addresses are refused unless a grant names them ([decision 0068](0068-lessons-from-javascript-and-python-security.md)), and the refusal gives the line to add.
- **The address is checked as the connection is made,** so a public name that leads somewhere private is refused, and a second answer from DNS can't slip in between. An address written as a number, in any of its spellings, is checked before that.

## Why

- **The second option** hides the most, but the host would have to know each service's way of taking a key, and the program couldn't choose between two keys.
- **A key bound to its host** turns "the key isn't printed" into "the key can't leave", which is what the Stripe client has to show.
- **`Reveal` apart from `Env`,** since `Env` covering it would give the reading of keys to every program with a setting.

## What this doesn't claim

- A service that repeats a request's headers in its answer gives the program its key. The host takes a key's exact text out of an answer to the request that carried it; a service that changes it first gets past that.
- A key used within its host can do all it can do there. A key that can only do little is still the best limit.
- A binding's JavaScript runs with the host's whole power, as today.
- In a page there are no keys: whoever opens the page can read them. `Env.Secret` is refused there.

## Measured before it was written

Refusing the address as the connection is made works on Node 24.20, Bun 1.4.5 and Deno 2.9.6, by one way: `node:http` with a `lookup` of our own. Their `fetch` can be told only on Node. Cloudflare's workers and pages have no such hook, and are held by their platform's own rules; what `workerd` does by itself is to be tried.

## Order

1. `Secret<T>`, hidden everywhere a value becomes text, with an attack for each place.
2. `Env`, the manifest's `[run.secrets]` and `cairn run`'s options for both.
3. `Net` by host, redirects included, and private addresses on each host.
4. `Auth`, the key put in by the host, and answers cleared of it.
5. `Reveal`, `cairn why`, the threat model and the documents.
6. The Stripe client, by a fresh agent; then a review by another.

## Settled while building it

- **Beside the host, a header is one text:** `"api.anthropic.com in x-api-key"`, the same in the manifest and after `--secret`. A command names where a secret may go and never its value, which other programs on the machine could read; a value given by mistake is refused without being repeated.
- **Node checks the address through the agent its own `fetch` connects with,** so what else `fetch` does is unchanged. Deno and Bun take no such agent, and there the request is made with `node:http`. `workerd` refuses a name that leads to this machine by itself, tried on the pinned version.
- **A name granted by a host still can't lead to a cloud's metadata;** a grant of that address can.
- **A key ending in a line break got through at first.** The header is sent without the break, so the text taken out of the answer wasn't the text sent. The attacks found it; the key is trimmed before both now. The forms JSON and a URL give a key are taken out as well.
- **The review found three ways to work a key out,** none of which prints it. Fixed, and kept as attacks:
  - A streamed answer was held back wherever its end looked like the start of the key. A program that wrote the text could see that, and so guess the key a character at a time, from a server that never repeats one. What is held back now depends on line breaks and length only.
  - `Range` asked an answer for its two halves, with half a key in each. Refused at a host named for a key, with any answer that is a part.
  - On Deno and Bun two instances shared connections, and a program could write its own `Content-Length`, hide a second request in a first, and read the answer to somebody else's. Connections are each instance's own, and the headers that frame a request are the host's.
- **Two more came from following those.** An answer is cleared by its host, not by whether the request carried the key, since a service can show the last request to the next. And a program's own `Host` header reached another site at a granted address.
- **A second review broke one of the fixes.** `Auth.Header("Host", Secret.Of(...))` still wrote a framing header, since the check stood where a program's own headers are read. It stands where a request leaves now, for whatever put a header there. The rest held.
- **A secret the program made** may go to any host the run may reach: the first of the two choices below.
- **A test run is held to the hosts it is granted.** `cairn test --grant "Net(localhost:8080)"` first gave its tests plain `Net`: every public host, and not the one named. The developer who built the Stripe client met it.
- **`Body.Form` and `Http.Encode` came with it.** The service this record names as its test takes forms, not JSON, and the first client for it had to write its own encoder. A value written into a form or an address by hand can add a field or a path of its own.

## Open

- Whether a `Secret<T>` made by the program from an answer (a token from a sign-in) should name its host when it is made.
- Whether code mode's tools may take a `Secret`. Not in this milestone: a tool's key stays with the tool.
