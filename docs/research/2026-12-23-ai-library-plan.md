# Plan for Cairn's AI library

An independent agent's plan, 23 December 2026, kept as it was handed back. It is a proposal: what is decided from it gets a decision record. Nothing in it is built.

**Recommendation.** Make the first release two methods and one error type: `Llm.Ask<T>`, `Llm.Text`, `ModelError`. Models, keys, tuning and limits live in `cairn.toml`. Leave tools, chats, agents and evals for later 0.1.x releases.

**What I ran:** `cairn check`, on small programs only. Nothing was executed and no model was called. I read Anthropic's pages in full or searched their text. The OpenAI, Google, Ollama and vLLM facts come from a page-summarising tool, so re-read those pages before coding against them.

**Before v0.1.0 ships:** `[Range]`, `[MaxLength]` and `[Pattern]` are accepted and do nothing. A record using `[Range]` checks clean, and in the compiler source the three names appear only in the list of known attributes. Enforcing them in `Json.Read` later would change running programs. Add a "not checked yet" warning now.

## 1. What works today

This passes `cairn check`:

```cairn
// cairn run --grant "Net(api.anthropic.com)" --grant Clock --secret ANTHROPIC_API_KEY=api.anthropic.com triage.crn
uses Net, Env, Clock;

using Std.Env;
using Std.Http;
using Std.Json;
using Std.Time;

enum Sentiment { Positive, Negative, Mixed }

record Review(int Stars, Sentiment Sentiment, string Summary, List<string> Problems);

// The schema, by hand. Nothing checks that it matches `Review`.
let ReviewSchema = """
{"type":"object","additionalProperties":false,"required":["stars","sentiment","summary","problems"],"properties":{
"stars":{"type":"integer","description":"1 to 5"},
"sentiment":{"type":"string","enum":["Positive","Negative","Mixed"]},
"summary":{"type":"string","description":"One sentence, under 30 words."},
"problems":{"type":"array","items":{"type":"string"}}}}
""";

record Message(string Role, string Content);
record Block(string Type, string? Text);
record StopDetails(string? Category, string? Explanation);
record Usage([Name("input_tokens")] long InputTokens, [Name("output_tokens")] long OutputTokens);
record Answer(
    List<Block> Content,
    [Name("stop_reason")] string? StopReason,
    [Name("stop_details")] StopDetails? StopDetails,
    Usage Usage);

enum AskError {
    Key(EnvError Why),
    Http(HttpError Why),
    Status(int Code, string Body),
    Stopped(string Reason),
    BadReply(string Why, string Raw),
}

// `Body.Json` can't embed JSON text that is already written, so the request is glued together.
string RequestText(string prompt) =>
    "{\"model\":\"claude-haiku-5-5\",\"max_tokens\":4096,\"messages\":" + Json.Write([Message("user", prompt)])
        + ",\"output_config\":{\"format\":{\"type\":\"json_schema\",\"schema\":" + ReviewSchema + "}}}";

async Result<HttpResponse, HttpError> SendWithRetry(string body, Secret<string> key) uses Net, Clock {
    var attempt = 0;
    while (true) {
        let sent = await Http.Post(
            "https://api.anthropic.com/v1/messages",
            Body.Text(body, "application/json"),
            headers: ["anthropic-version": "2026-10-21"],
            timeout: Duration.Seconds(120L),
            auth: Auth.Bearer(key));
        let again = match sent {
            Ok(r) => r.Status == 429 || r.Status >= 500,
            Err(HttpError.Unreachable(_)) => true,
            Err(_) => false,
        };
        attempt += 1;
        if (!again || attempt == 3) return sent;
        let seconds = match sent {
            Ok(r) => match long.Parse(r.Header("retry-after") ?? "") {
                Some(n) => n,
                None => 1L,
            },
            Err(_) => 1L,
        };
        await Time.Sleep(Duration.Seconds(seconds));
    }
}

async Result<Review, AskError> Triage(string text) uses Net, Env, Clock {
    let key = Env.Secret("ANTHROPIC_API_KEY").MapErr(e => AskError.Key(e))?;
    let response = (await SendWithRetry(RequestText($"Classify this product review.\n\n{text}"), key)).MapErr(e => AskError.Http(e))?;
    if (!response.Ok) return Err(AskError.Status(response.Status, response.Text()));
    let answer = response.Json<Answer>().MapErr(e => AskError.Http(e))?;
    if (answer.StopReason != Some("end_turn")) return Err(AskError.Stopped(answer.StopReason ?? "nothing said"));
    var raw = "";
    foreach (block in answer.Content) {
        if (block.Text is Some(t)) raw += t;
    }
    return Json.Read<Review>(raw).MapErr(e => AskError.BadReply($"{e.Path}: wanted {e.Wanted}, found {e.Found}", raw));
}

match await Triage("The kettle looks great and boils fast, but the lid broke after a week.") {
    Ok(review) => {
        Console.Print($"{review.Stars} stars, {review.Sentiment}: {review.Summary}");
        foreach (p in review.Problems) Console.Print($"  - {p}");
    },
    Err(e) => Console.Print($"failed: {e}"),
}
```

**Painful:**
- The schema is a second copy of the type.
- The request is glued text.
- Stop reasons, retries and the model's name are the author's job.
- `Http.Post` times out at 30 seconds by default.
- `Http.Stream`'s idle limit is also 30 seconds, and Anthropic's pings [can be 30 seconds apart](https://platform.claude.com/docs/en/build-with-claude/structured-outputs).

**Impossible:**
- a token limit the host enforces
- replaying a call in a test
- `uses Llm` in place of the wider `Net`
- a schema made from the type

## 2. What providers offer now

| | [Anthropic](https://platform.claude.com/docs/en/build-with-claude/structured-outputs/schema-rules) | [OpenAI](https://developers.openai.com/api/docs/guides/structured-outputs) | [Google](https://aistudio.google.com/docs/structured-output) | Open models |
|---|---|---|---|---|
| Schema | No recursion, `oneOf`, open maps or number limits; lengths not enforced | Every field required, object root, 10 levels, closed objects | Ignores lengths; treats `oneOf` as `anyOf` | [vLLM](https://docs.vllm.ai/en/latest/features/structured_outputs.html) and [Ollama](https://docs.ollama.com/capabilities/structured-outputs) take `response_format`; Ollama's cloud doesn't |
| Temperature | [Any value is a 400](https://platform.claude.com/docs/en/api/versioning) in API version 2026-10-21 | [Some models return 400](https://developers.openai.com/api/docs/guides/reasoning) | Not checked | Ollama accepts it |
| Cache | [Opt-in; a write costs 1.25x](https://platform.claude.com/docs/en/about-claude/pricing) | [Automatic; newer models charge 1.25x to write](https://developers.openai.com/api/docs/guides/prompt-caching) | Read price, plus storage on some models | Not checked |
| Keeps requests by default | No for structured output, some models excepted | [Responses API: 30 days](https://developers.openai.com/api/docs/guides/your-data) | [Yes: 55 days paid, 1 day free](https://aistudio.google.com/docs/interactions-overview) | Depends on the server |

**Common enough for one interface:** prompt, system text, output limit, a JSON Schema subset, stop reason, token counts, retry hints.

**Not common:** temperature, effort, caching, prices, and what must be sent back between turns.

- **A 429 doesn't always mean "wait".** Anthropic's [spend-cap 429 has no `retry-after`](https://platform.claude.com/docs/en/api/errors) and keeps failing. OpenAI [uses 429 for billing too](https://developers.openai.com/api/docs/guides/rate-limits).
- **Refusals arrive as HTTP 200** on [Anthropic](https://platform.claude.com/docs/en/build-with-claude/refusals-and-fallback).
- **Prices have tiers and dates.** Haiku 5.5 costs five times more [past 100,000 prompt tokens](https://platform.claude.com/docs/en/about-claude/pricing). Some Gemini prices [change on 1 January 2027](https://aistudio.google.com/docs/pricing).
- **APIs shift.** Google calls `generateContent` legacy. OpenAI [recommends Responses](https://developers.openai.com/api/docs/guides/migrate-to-responses) but still supports Chat Completions.

## 3. Best in class

**Copy:**
- Pydantic AI's [host-side limits, with 50 requests by default](https://pydantic.dev/docs/ai/core-concepts/agent/).
- Its [switch that blocks real calls in tests](https://pydantic.dev/docs/ai/guides/testing/).
- The AI SDK's [mismatch error, which carries its cause](https://ai-sdk.dev/docs/ai-sdk-core/generating-structured-data).

**Avoid:**
- **Hidden prompts.** Thoughtworks put LangChain [on Hold in 2024](https://www.thoughtworks.com/en-gb/radar/languages-and-frameworks/langchain) for hiding what happens underneath.
- **Churn.** The AI SDK [renamed much of its surface again in v7](https://ai-sdk.dev/docs/migration-guides/migration-guide-7-0). A user reported that a [patch release broke older clients](https://community.vercel.com/t/backward-compatibility-and-breaking-changes/27946) by adding a field.
- **A dependency that holds everyone's keys.** LiteLLM was [compromised twice in 2026](https://www.helpnetsecurity.com/2026/10/22/litellm-compromised-supply-chain-attack-pypi-docker/).

## 4. The smallest useful release

**In:** `Ask<T>`, `Text`, schemas from types, two adapters, call and token limits, recordings.

**Later, in order:** streaming; tools with append-only chats; `Extract`, tags and agents; evals.

These three pass `cairn check` against a stand-in `Llm` and `ModelError` I declared myself.

```cairn
uses Llm;
using Std.Ai;

enum Mood { Positive, Negative, Mixed(string Reason) }

record Review(
    [Range(1, 5)] int Stars,
    Mood Mood,
    /// One sentence, under 30 words.
    [MaxLength(200)] string Summary,
    List<string> Problems);

match await Llm.Ask<Review>("Classify this review.\n\nBoils fast, but the lid broke.", model: "fast") {
    Ok(review) => Console.Print($"{review.Stars} stars, {review.Mood}: {review.Summary}"),
    Err(ModelError.Mismatch(path, wanted, _)) => Console.Print($"the answer didn't fit: {path} should be {wanted}"),
    Err(e) => Console.Print($"no answer: {e}"),
}
```

```cairn
uses Llm, Serve;
using Std.Ai;
using Std.Http;

record Question(string Text);

async Response Answer(Request request) uses Llm {
    let question = match request.Json<Question>() {
        Ok(q) => q,
        Err(e) => return Response.Invalid(e),
    };
    return match await Llm.Text(question.Text, system: "Answer in two sentences.", model: "fast") {
        Ok(text) => Response.Text(text),
        Err(ModelError.Spent(_)) => Response.Text("That question is too big.").WithStatus(413),
        Err(ModelError.Busy(_)) => Response.Text("Try again in a minute.").WithStatus(503),
        Err(_) => Response.Text("No answer.").WithStatus(502),
    };
}

await Http.Serve(Answer);
```

```cairn
using Std.Ai;

enum Topic { Billing, Shipping, Other }
record Routed(Topic Topic, [Range(1, 3)] int Urgency);

async Result<Routed, ModelError> Route(string message) uses Llm =>
    await Llm.Ask<Routed>($"Route this message.\n\n{message}", system: "3 means money was lost.", model: "fast");

string Queue(Routed routed) => match routed.Topic {
    Topic.Billing => if (routed.Urgency == 3) "billing-now" else "billing",
    Topic.Shipping => "shipping",
    Topic.Other => "people",
};

[Replay("recordings/route.jsonl")]
test "a double charge goes to billing at once" {
    let routed = (await Route("You charged me twice!")).Unwrap();
    Assert.Equal(Queue(routed), "billing-now");
}
```

## 5. What is promised for good

```cairn
public opaque record Llm() {
    public static async Result<T, ModelError> Ask<T>(string prompt, string system = "", string model = "default",
        int maxTokens = 16_000, Duration timeout = Duration.Minutes(5L)) uses Llm;
    public static async Result<string, ModelError> Text(/* the same parameters */) uses Llm;
}

public enum ModelError {            // may gain cases: a match needs `_`
    Refused(string Why),
    CutOff(int MaxTokens),
    Mismatch(string Path, string Wanted, string Found),
    TooLong(string Why),
    Busy(Duration? RetryAfter),
    Spent(string Budget),           // the host's limit; nothing was sent
    Rejected(int Status, string Message),
    Unreachable(string Why),
}
```

```toml
[llm.fast]
model = "anthropic/claude-haiku-5-5"
key = "ANTHROPIC_API_KEY"
calls = 100
tokens = 500000

[run]
grant = ["Llm(fast)"]

[run.secrets]
ANTHROPIC_API_KEY = "api.anthropic.com"
```

- **Model names:** code uses only the host's names, such as `"fast"`. Cairn ships no list of models, prices or window sizes. An unknown name in a project is a compile error.
- **Schemas:** the compiler accepts only what every provider takes, so no maps and no recursion. Loosening that later breaks nothing.
- **Room to grow:** without a new rule, even adding `Llm.Stream` later is breaking, because a program may have added that name with `extend` (`extend Http` checks clean today). So refuse `extend` on `Std.Ai`'s types, and build enums that require `_`.

**Where spec/05 is wrong or out of date:**
- `temperature:` is refused by Anthropic's current API. Example 08 uses it.
- `oneOf` and open maps in the schema table are refused by both Anthropic and OpenAI.
- `Llm.Ask(prompt)` beside `Llm.Ask<T>(prompt)` can't be declared: I got C0211.
- Example 08 expects `"Stars"` in the schema, but Cairn's JSON uses `stars`.
- `RateLimited(Duration)` needs an optional wait.
- `Cancelled` can never be seen, since a cancelled call runs no further line.
- **Clearing old tool results (0054) breaks Anthropic conversations.** Changing an earlier message invalidates the thinking after it, and newer models [return a 400](https://platform.claude.com/docs/en/build-with-claude/preserved-thinking/prefix-checks). Redesign this before `Chat`, using the provider's own clearing.
- The default `maxContext` needs a table of model windows, which goes stale.

## 6. Security and cost

| Risk | Defence | What remains |
|---|---|---|
| Prompt injection | No tools in the first release, so text can only change the answer | A wrong answer that fits the type |
| An answer deciding what runs | Enums with exhaustive `match`; `uses` and grants bound the reach | A free-text field passed to a sensitive call; tags come later |
| Keys | The host adds the key; the program needs neither `Env` nor `Net`; refused in a page | What the key can do at its provider |
| Data leaving unnoticed | `uses Llm`, a grant per model name, `cairn why Llm`; adapters always send `store: false`; no fallback to another company unless listed | Providers' abuse logs |
| Runaway spending | Limits on by default, per run and per request under `Serve`; `maxTokens` reserved before sending; retries count | Overshoot by the prompts in flight; no money figure |

A money limit waits, because the tiers and dates above would make it wrong. Set a spend limit at the provider as well.

## 7. Testing with no money

- **Adapters:** a local server replays hand-written provider answers: success, refusal, cut-off, 429 with and without a wait, a dropped stream, a bad schema.
- **Programs:** `[Replay]` answers from a file, and a hand-written line works too, so no separate stand-in API is needed. A test without a recording fails and never calls out.
- **CI:** both of the above, with no keys.
- **Recordings need their own promise.** `docs/promises.md` says another Cairn version refuses a trace. For paid recordings, each upgrade would mean paying again. Give model recordings a versioned format that every 0.1.x reads.
- **Cost of recording:** twenty Haiku 5.5 calls at 500 tokens in and 2,000 out come to about two cents.
- **Possible funding:** Anthropic says Max plans include [$100 of API credit a month](https://platform.claude.com/docs/en/about-claude/api-credits-for-subscribers), once claimed.

## 8. Milestones

| | Work | Proved by | Alongside the database? |
|---|---|---|---|
| A1 | Types that may grow: `_` required, `extend` refused | Corpus programs | Yes, and it should come first: `Std.Db` needs it too |
| A2 | Schema from a type, in a new compiler file | Golden files; every refused shape has an error | Yes |
| A3 | Two adapters, in a new JavaScript file | The local server's cases on Node 22, 24 and 26 | Yes |
| A4 | Join them: `Std.Ai`, `[llm]`, grants, limits | Example 08 builds under 60 KB; an over-limit call never leaves | No: it shares the manifest, namespace, `uses` and loader files with the database |
| A5 | `cairn test --record` and replay | Example 08's tests pass offline; an older recording still reads | After A4 |
| A6 | Independent review, one small live run, release | Attacks kept as tests; a fresh agent builds from the docs alone | After A5 |

A1, A2 and A3 can go to three agents at once. A4 can't be split. A2 also serves the tool server. Streaming and then tools follow, each as its own release.

## 9. Decisions for the maintainer

1. **May `Std.Ai`'s types grow in 0.1.x, by refusing `extend` and requiring `_`?** Yes. If not, streaming and usage must ship in the first release.
2. **Do models, tuning and limits live only in `cairn.toml`, with limits in tokens rather than money?** Yes.
3. **Which adapters come first?** Anthropic Messages, and OpenAI-style Chat Completions. The second should also reach local servers and Gemini's [beta endpoint](https://aistudio.google.com/docs/openai).
4. **Will every 0.1.x read older model recordings?** Yes.
5. **Will you claim the API credit for A6's live run?** Yes, if your plan qualifies. Read its terms first, since linking accepts them.

## The three biggest risks

1. **Providers move faster than a promise.** Anthropic removed temperature in its October API version. The small surface is the defence, but adapters will need steady upkeep from one person.
2. **The adapters become trusted code that holds keys and counts spending.** A mistake there costs users money. It needs its own review.
3. **Tools and chats are harder than spec/05 assumes.** Append-only history undoes part of 0054, and injection becomes serious once a model can act. Don't promise a date for them with the first release.
