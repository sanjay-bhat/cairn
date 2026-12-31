# 0152: A test's web calls, answered from its recording

- Status: accepted (v0); it extends [0115](0115-recorded-answers.md)
- Date: 2026-12-31

## Context

A test never asks a model: its questions are answered from a file (0115). Its web requests had no such thing. A test either allowed itself the network, and depended on somebody else's server that day, or it didn't test the code that calls one. What a program does when a service is slow, gone or half-way through a sentence was hardly ever tested, and that is where programs break. The readiness score named it as missing.

## Options

1. **A stand-in for `Http` that the test writes,** as mocks are elsewhere. The program has to be built to take one, and the test then says what the author believes the service does.
2. **A server of the test's own.** The most real, and a second program to write for each.
3. **The recording that is there already, with a line for a request.**

## Decision

**The third.** `[Replay("recordings/orders.jsonl")]` answers a test's requests as it answers its questions, and `cairn test --record` sends the requests of each test that lacks an answer ([chapter 5](../../spec/05-ai.md#tests-with-recorded-web-calls)).

- **The answer takes the place of the connection, and of nothing else.** The program's own request goes through all that a real one does: the headers it may set, redirects, limits on size, the clearing of keys. A redirect is a line of its own.
- **Such a test needs no `[Allow(Net)]`.** Nothing leaves it. With `[Allow(Net)]` it has the network, as a test that says both had before.
- **A recording is held to the run's hosts.** It sends what the tests send, to a real service, and a test is easier to get wrong than a program. So it reaches what `[run]` grants, or this command, and says which hosts before it does.
- **No key is written.** `auth:`'s header is `***`, and so is a header that sounds like a key. The answer is cleared as it is for the program. If one of the run's keys is still in the line, nothing is written.
- **Failures are written by hand:** a status, `TimedOut`, `Unreachable`, or an answer that is `cut`. A real 429 or 500 isn't kept, because the test would hear about that afternoon for good.
- **A secret is a stand-in in a test,** 32 bytes that everybody has, so a test of a call with a key needs none, and neither does CI.
- **No real clock.** A request that is answered from a file can't be late, however slow the machine.
- **Each test has its own requests.** Tests may share a file, and a model's answer in it is for whoever asks the question. A service's answer depends on what it was sent before, so a recorded one is for the test that sent it, and a test that lacks one is recorded whole. A line written by hand is for any test.
- **What a held key made is `***`,** in hex or base64, in the file and in what is looked for. The stand-in makes another signature than the real key did, so a signed request would fit no line.

## Why

One file, one attribute and one command, which people know from the models. What the service really said is a better test than what somebody remembers it says, and the failures, which nobody can order from a service, are one line each.

## What the review found

An independent reviewer had it before it went out. The first version answered a test from another test's line, so "no orders after buying one" could pass. A signed request passed when it was recorded and never again. A test that was granted a setting had lost it. A request that the program gave up on, as one of two in a race, couldn't be kept. The last three points above, and a test for each find, are from that.

## Consequences

- A file with a request in it is version 3, which `0.2.1` refuses to read. Files without one are as they were.
- `[Replay]` on a test that allows no `Net` and used it was an error (C0267), and now builds. No program that built changes.
- A response's own copy of bytes that aren't text no longer counts as a buffer that the test left behind. It did in `0.2.1`, where a test that was sent a picture couldn't pass.

## Open

- **Each request failing in turn.** An attribute could run a test once for every request in it, with that one failing, and look for a panic. The lines above are what it would be made of.
- **An answer in pieces, or late.** A stream comes whole, so a test can't see a program wait for its second half.
- **Evals.** Their requests go nowhere yet: an eval that needs one has it allowed by name.
