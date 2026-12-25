# 0115: a test's model answers from a file

- Status: accepted (v0); it builds what [chapter 5](../../spec/05-ai.md#tests-with-recorded-model-calls) sketched, and answers [0114](0114-asking-a-model.md)'s seventh point
- Date: 2026-12-24

## Context

A program that asks a model can't be tested by asking one: each run would cost money, need a key and the network, and say something else. Until now such a test failed. The plan for the AI library asked for answers kept in a file. What was left open is how a question finds its answer there, what is said when it doesn't, and what a recording may cost or destroy.

## Decision

```cairn
[Replay("recordings/route.jsonl")]
test "a double charge goes to billing at once" { ... }
```

1. **`cairn test` never asks a model.** A question is answered from the file the test names. Where the file has no answer, or the test names no file, the test fails there, whatever the program does with errors, and says to run `cairn test --record`.
2. **`cairn test --record` asks for what is missing or stale, and `--record=all` for everything again.** It does so because the flag was typed, and never otherwise. It says first how many tests it will record and which models they ask, with their limits, and afterwards how many calls and tokens it used. The limits of `[llm.<name>]` hold for the whole recording of a project.
3. **One JSON object to a line,** the prompt in full:

   ```json
   {"test":"a double charge...","model":"fast","from":"anthropic/claude-haiku-5-5","system":"...","prompt":"...","schema":"sha256:3499485065a16f3e","maxTokens":16000,"tokens":412,"answer":{"topic":"Billing","urgency":3}}
   ```

4. **A line answers the question it says.** A question is the model's name, the system text, the prompt, the type's schema (by its hash) and `maxTokens`. The first line this test hasn't used that fits is the answer, so a question asked twice takes two lines, in order. What a line leaves out, it doesn't ask about.
5. **A question that changed is stale, never read as the new one.** The test says which part changed, and for a prompt, where.
6. **`from` is the model that answered. A line without it is a person's,** and no recording asks for it again or takes it out. `{"prompt": "...", "error": {"kind": "Busy", "retryAfterMs": 2000}}` tests what no model will do when asked to. Every case of `ModelError` can be written.
7. **A recording keeps what the model said, and its refusals:** `Refused`, `CutOff`, `Mismatch`, `TooLong`. `Busy`, `Unreachable`, `Rejected` and a limit reached are about that day, so the test fails and nothing of it is written.
8. **A test's answers are written together, once it has them all,** and the file is replaced whole. Tests before one that failed keep theirs. Lines are in the order the tests ask, so recording again changes only what changed.
9. **Limits count in a replay as in a run,** each test being a run of its own. A line's `tokens` are what its answer spent. No wait is waited for, and `RetryAfter` comes back.
10. **A test with `[Replay]` that asks nothing fails** ([0109](0109-a-limit-that-isnt-held-is-refused.md)). A line no test asked for is a note, not a failure.
11. **The file is a `.jsonl` inside the project** (or beside a file that is no project's), and no link leads out. Anything else is C0320, or refused when it is opened.
12. **The file has a version, 1, and every later `0.1.x` reads it.** A key it doesn't know is passed over.

## Options for finding the answer

**A. By position:** the third question takes the third line. A question added at the start gives every later one the wrong answer.

**B. By a hash of the question,** the only thing the line says of it. It is exact, and says nothing when it misses. Nobody can write such a line by hand.

**C. By the question itself,** as chosen. The prompt is there to be reviewed, the difference can be shown, and a person may leave parts out. The schema alone is a hash, since it is long and says what the type beside it says.

## Why

- **A wrong answer read as the right one is the one failure nobody would notice,** so whatever was sent to the model counts, doc comments of the type included.
- **An answer is paid for.** A test that is renamed keeps its answers, two tests may share one, and a question the program stopped waiting for is kept too.
- **Only the flag spends money.** A variable or a missing file that turned recording on would do it on somebody's build server.

## Consequences

- **A recording holds the prompts and the answers as text, and gets committed.** What is private in them is then in the repository. The docs say so.
- No key, header or address is in one. Answers come cleared of the run's keys ([0111](0111-every-answer-is-cleared.md)), and a question that holds a key isn't recorded.
- **A compiler that writes a type's schema differently makes every recording of it stale.** The order of an object's keys doesn't count; anything else does. `tests/recordings/v1` is a file of version 1 with the program it came from, never edited, whose tests would fail.
- **Pointing `fast` at another model doesn't make its answers stale:** a test needs no `cairn.toml` to pass. `from` says who answered, and `--record=all` asks the new one.
- While a real question is out, the test's clock stands still, so a program that gives a model ten seconds is recorded as it will be replayed.
- Files that are no project's each have the limit to themselves, since each is built and run alone.
- There is no way yet to record one test of a file: name the file.
- Two commands that record in one file take turns to write it: a `.lock` beside it says one is, for as long as a write takes. The review of this found that the second took out what the first had paid for.
- The loader of a built program has none of this.
