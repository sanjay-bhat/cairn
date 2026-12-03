# How Cairn got here, explained for new developers

This is the story of how a programming language gets built, told through the first five days of one: Cairn. You don't need to have built a language, or to know any of the jargon. Every term is explained the first time it shows up, and there's a [list of them](#words-used-on-this-page) at the end.

Everything here comes from the project's own records. If you want the precise version with every option that was weighed, read [the record for experienced developers](expert.md). If you'd like pictures, read [the story](story.json).

## The short version

Cairn is a new programming language for building AI software. Its makers wanted three things:

1. It should look familiar, so people can read it on day one.
2. It should be hard to write bugs in, for people and for AI models that write code.
3. A program should only be able to touch what it says it touches, so you can run code you didn't write (or that an AI wrote) without fear.

Between 28 November and 2 December 2026 the project wrote the language down, built a working version of it, built the tools around it, and then built a machine that hunts for its own mistakes. Along the way it made 34 written decisions. This page walks through them in order.

## First, what is a programming language made of?

A few words that the rest of the page needs.

**Source code** is the text a programmer writes. Here is a whole Cairn program:

```cairn
let name = "Cairn";
Console.Print($"Hello from {name}!");
```

A computer can't run that text directly. A **compiler** is a program that translates source code into something a computer can run. Cairn's compiler is called `cairn`, and it is itself written in another language, Rust.

A compiler works in steps:

1. The **lexer** cuts the text into words and symbols, called tokens: `let`, `name`, `=`, `"Cairn"`, `;`.
2. The **parser** works out the structure: "this is a `let` that gives `name` a value".
3. The **checker** looks for mistakes before the program ever runs: a misspelt name, a number used where text is needed.
4. **Code generation** writes the output the computer runs.

What the compiler says when it finds a mistake is called a **diagnostic**: an error message, usually with the line it happened on.

Cairn's compiler doesn't write code for one kind of chip. It writes **WebAssembly** (Wasm for short), a compact format that every modern browser can run, and so can servers. WebAssembly runs inside a **sandbox**: a sealed box where a program can only reach the outside world through doors that whoever runs it chose to open. That sealed box turns out to be the heart of Cairn's design.

## Day one: writing it down before building it

*28 November 2026. Decisions 1 to 12.*

The project's first step wasn't code. It was a **specification** (spec for short): a written description of exactly what the language is. Alongside it came ten example programs that had to agree with the spec, and a set of **decision records**. A decision record is a short document that says: here was the question, here are the options we looked at, here is the one we picked, and here is why. Nobody is allowed to rewrite one later. If the project changes its mind, it writes a new record that replaces the old one, and both stay. That is why this history can be told at all.

Twelve decisions were made that first day. The big ones:

### What is Cairn for? (decision 1)

AI software. That means two things: programs that call AI models, and code that AI models write. It does *not* mean the heavy maths of training a model; that stays in Python.

### What does it look like? (decision 2)

Cairn borrows its looks from C#, a language millions of people already read, and its safety rules from Rust, a language famous for catching mistakes early. Two examples of those rules:

**No `null`.** In many languages any value might secretly be "nothing" (`null`), and using it crashes the program. In Cairn, a value that might be missing has a different *type*, written with a question mark, and the checker makes you deal with the missing case. If you write `null` out of habit, the compiler tells you what to write:

```text
error[C0113]: Cairn has no `null`
  --> errors/C0113-null.crn:2:21
   |
 2 | let name: string? = null;
   |                     ^^^^ absence is `None`
help: use `None`
```

That `C0113` is an **error code**: every kind of mistake has a number that never changes, so people and tools can look it up. The last line is a **fix**: the compiler doesn't only complain, it offers the correction, in a form a tool can apply automatically.

**Nothing forgotten.** When your code handles several cases, the checker makes sure you covered them all. Forget one, and it names it:

```text
error[C0209]: `match` doesn't handle `Empty`
```

### Where does it run, and who cleans up? (decisions 3, 10 and 11)

Programs use memory, and something has to give memory back when it's no longer needed. Some languages make the programmer do it by hand (fast, but easy to get wrong). Others have a **garbage collector**: a helper that finds memory nobody is using and frees it. Cairn uses the garbage collector that is already built into browsers and other WebAssembly hosts, so it doesn't have to ship its own.

The project looked at other ways to run programs (turning them into the chip's own instructions, or into JavaScript, or building a private engine) and turned each down. WebAssembly won because of the sandbox.

### What can a program touch? (decision 5)

This is Cairn's signature idea. A function that reaches outside the program has to say so, with the word `uses`:

```cairn
async Result<Order, NotFound> GetOrder(string id) uses Net { ... }
```

`uses Net` means "this function talks to the network". A function with no `uses` can only calculate. The compiler checks this, and the sandbox enforces it: a program that never said `uses Net` isn't given a door to the network at all. These are called **permissions** (or capabilities).

Why does it matter? Because today people run code they didn't write all the time, including code an AI wrote a minute ago. With permissions you can read one line and know the worst a piece of code could do.

An honest note, which the project itself insists on: the compiler *checks* permissions today, but the part that *enforces* them when a program runs isn't built yet. It is planned for a later stage.

### The smaller ones

- Code written once to work with many types, such as a list that can hold numbers or names (programmers call this **generic** code), is compiled into a separate copy for each type it is used with. That is one way of doing it to build and test, not two (decision 4).
- Text follows the same rules as C# and JavaScript (decision 6).
- There is a **size budget**: hard limits on how big Cairn's output may be, checked automatically, so it can't quietly bloat (decision 7).
- Libraries will be fetched from git, the tool programmers already use to share code (decision 8).
- Cairn files end in `.crn` (decision 9).
- Editors will be supported through one shared helper program (decision 12).

## Days one and two: building the compiler

*28 to 29 November. Decisions 13 and 14.*

The work was split into **phases** (big stages) and each phase into **milestones** (checkpoints with a clear "done when"). Phase 1 had four milestones, and they follow the compiler's steps from earlier: read the text, check it, generate WebAssembly, then make it fast to re-check.

By the end of Phase 1 the compiler could run programs made of numbers and logic. Not yet the famous beginner's exercise Two Sum, though: that needs lists, and lists weren't built until Phase 2. The plan had promised Two Sum in Phase 1. The project wrote down that the plan was wrong and moved the goal, instead of pretending.

Two decisions came out of this phase:

**The compiler writes WebAssembly itself, and checks its own work (decision 13).** Before saving any output it runs a validator over it. If the output is bad, that is reported as the compiler's own bug, not left for the user to trip over later.

**A memory for answers, and a wall of examples (decision 14).** The compiler remembers what it worked out about each file, so asking twice costs nothing. This matters later, when an editor asks about your file many times a second. The same decision started the **test corpus**: a folder of small programs, each stored next to exactly what the compiler should say about it. A **test** is code that checks other code; the corpus is hundreds of them. Every error code has a program that triggers it. Writing the corpus found seven bugs in the compiler straight away.

### Checking the checker: independent reviews

Most of Cairn's commits name an AI model as co-author beside the project's maintainer (the person who owns the project and makes the final calls), and the record says the first three phases were "checked mostly by agents". An **agent** here means an AI model that can run tools, write files and work through a task in steps.

So how do you trust the work? The project's rule: after every milestone, a *different* agent, one that saw none of the work being done, reviews it and tries to break it. The second milestone was reviewed three times before it was accepted. You'll see what these reviews kept finding in a moment.

## How changes get in: branches and pull requests

Programmers keep their code in **git**, which records every change as a **commit** (a saved step with a message saying what it did). The shared copy lives on GitHub, in a **repository**.

Work happens on a **branch**: a separate line of work that doesn't disturb the main copy. Cairn's main copy is the branch called `main`. When work on a branch is ready, its author opens a **pull request**: a proposal that says "please merge these changes into `main`", which someone else can read and approve.

Cairn's rules about this changed a few times in its first three days, and since 30 November they have been strict: nothing gets into `main` without a pull request that the maintainer approves, and automatic checks must pass first. Those automatic checks are called **CI** (continuous integration): a computer that builds the project and runs every test on every change. Each merge into `main` also produces a **release**, a numbered version people can download. On 2 December the newest was 0.0.33.

## Days three and four: real data

*30 November to 1 December. Decisions 15 to 23.*

Phase 2 taught the compiler about data that lives in memory: records (a bundle of named values), lists, maps (look up a value by a key), and functions you can pass around like values. At the end, Two Sum finally ran:

```cairn
(int, int)? TwoSum(List<int> nums, int target) {
    var seen: Map<int, int> = [:];          // value -> index
    foreach ((i, n) in nums.Indexed()) {
        if (seen.Get(target - n) is Some(j)) {
            return Some((j, i));
        }
        seen[n] = i;
    }
    return None;
}
```

Notice the `?` after `(int, int)`: this function might find no answer, and its type says so.

Each new kind of data forced a question the spec hadn't answered, and each answer became a decision record. A few, in plain words:

- **What does a value look like when you print it? (decision 15)** Like the code that would create it: `Point(X: 1, Y: 2)`. You could paste it back into a program. That is easy for a person to read and easy for an AI to read.
- **When are two things equal? (decision 15)** Two pieces of data with the same contents are equal. Two objects that can each change over time are only equal to themselves.
- **How do you make sure an object is fully set up? (decision 17)** Set every field at the top of its constructor (the code that creates it), in plain statements. A simple rule the compiler can check, which closes the last way a "nothing" value could sneak in.
- **What can a list do? (decisions 18 to 20)** The project wrote down every operation, mostly with C#'s names because that is what people and AI models reach for first. Until then, the checker had accepted *any* name after a list, right or wrong.
- **What if text isn't a number? (decision 21)** Turning `"12"` into `12` gives back a maybe-number, never a crash.
- **Sharing bytes with JavaScript (decisions 22 and 23).** For images and other big blocks of raw data, Cairn got a special kind of memory that JavaScript can see without copying. The first design had three problems that showed up on its first day, so a second decision fixed them the same day. Decisions being revisited quickly is normal, and the record shows it.

In the middle of this, one decision looked much further ahead.

### Designing for AI as a user (decision 16)

The maintainer asked: what do AI agents need from a language that people don't? Four answers were chosen:

1. **Holes.** Let an agent write `todo()` wherever it hasn't decided yet, and have the compiler say what belongs there.
2. **A way to ask the compiler questions.** An agent can't see an editor's pop-ups, so give it a direct line.
3. **Budgets.** An AI program can spend real money on every model call. Let whoever runs it set a limit.
4. **Record and replay.** AI programs give different answers each run, which makes bugs hard to reproduce. Record everything a run touched, and you can play it back exactly.

The first two were built in Phase 3. The last two are planned for later.

## Day four: the tools around the language

*1 December. Decisions 24 to 31.*

A language is more than a compiler. Phase 3 built what surrounds it, all dated the same day:

- **`cairn test` (decision 24)** runs the tests written inside your program. Each test starts from a fresh copy of the program, so one test can't spoil another.
- **`cairn fmt` (decision 25)** is a **formatter**: it tidies spacing and indentation so everyone's code looks the same. It has no settings to argue over, and it checks that it changed nothing but spaces.
- **The playground (decision 26)** is a web page where you type Cairn and run it. The surprise: there is no server. The whole compiler was itself compiled to WebAssembly and runs in your browser. What you type never leaves your computer.
- **Benchmarks (decision 27).** A **benchmark** is a timed race. The same programs were written in Cairn, TypeScript and Rust and run in the same engine. If a change makes Cairn more than 10% slower, CI refuses it.
- **The language server and editor packages (decisions 28 and 29).** A **language server** is the helper that gives a code editor its red squiggles, pop-up types and "rename everywhere". Cairn built one, plus the small packages that plug it into editors. Here the project was honest again: the plan said nine editors, five were actually tested by running them, and the other four are labelled "untested" in plain sight.
- **A font (decision 30).** Code on the website is shown in JetBrains Mono, after its licence was read to be sure that was allowed.
- **Holes and the agent's direct line (decision 31).** The two ideas from decision 16, now real. Write `todo()` and the compiler tells you what fits:

```text
warning[C0231]: unfinished code: the way there
  --> bfs.crn:10:28
   |
10 |     let path: List<Cell> = todo("the way there");
   |                            ^^^^^^^^^^^^^^^^^^^^^ needs a `List<Cell>`
   = note: in scope with that type: `queue`, `seen`
   = note: returning that type: `Around(Cell)`
```

The direct line is called `cairn mcp`. **MCP** (Model Context Protocol) is a standard way for an AI agent to call tools. Through it an agent can ask Cairn's compiler "what type is this?", "where is this defined?" or "what does error C0113 mean?".

## Day four, evening: one sentence to aim at

*1 December. Decisions 32 and 33.*

With three phases built, the maintainer stepped back and wrote down what the project is *for*, in one line:

> The language your model writes and your product can safely run.

"Your model writes" is the first half: AI models should be able to write Cairn correctly. "Your product can safely run" is the second: thanks to permissions, you can run that code without fear. The decision adds a rule of honesty: never show that line without also saying what works today, because the second half isn't fully true until permissions are enforced.

Then the plan was re-read against that line, and it had weaknesses. Nobody had *measured* whether models write Cairn well. And, in the record's own words, speed had outrun checking: three phases built in days, with the reviews repeatedly finding the same kind of bug. So the plan gained two things before moving on: a bug-hunting machine, and a public scoreboard of how well AI models write Cairn.

## Day five: the machine that hunts bugs

*2 and 3 December. Decisions 34 and 35.*

The bug the reviews kept finding was this: a program that the checker said was fine, which then failed in the next step. For an AI agent that is the worst kind of bug, because it trusts "no errors" and then gets stuck.

Finding these by hand doesn't scale, so the project built a **fuzzer**: a program that makes thousands of slightly broken programs and feeds them to the compiler to see what goes wrong. Cairn's fuzzer takes every real program in the repository and changes it a little at random: swaps a name, drops a line, moves a piece. Then it holds the compiler to five promises. The main one: *if the checker says no errors, the program must build.*

Randomness needs a starting number, called a **seed**. The same seed always produces the same programs, so when the fuzzer finds a bug it prints the seed, and anyone can make that exact bug happen again.

What happened:

- While it was being built, the fuzzer ran about 75,000 programs and found about 35 bugs. Ten kinds turned up in the first four seconds.
- A reviewer then noticed it only came back clean on the one seed it had been built with. Other seeds found about 20 more.
- Run at full size (60,000 programs per seed), four more rounds found about 30 more, including one that had already been released.

And it still isn't clean. In the last round half the seeds came back with nothing, but two attempts at a deeper fix made things worse and were set aside on a separate branch instead of being merged. The project's notes say the remaining problem "needs designing, not patching". The next section is what that design turned out to be.

The same milestone made crashes easier to understand. When a Cairn program stops because of a bug (a **panic**), it now says exactly where:

```text
panic: index 5 is out of range for a list of 3
    at Third (lists.crn:3:16)
    at Outer (lists.crn:8:16)
    at main (lists.crn:14:18)
```

### One answer instead of two (decision 35)

Fixing the fuzzer's finds one at a time was not ending. Each round fixed a few and the next round found a few more. So the question changed from "what is this bug?" to "why do these bugs keep coming?".

The answer: two parts of the compiler were each answering the same two questions on their own. The **checker** (which reads your code and reports mistakes) and the **builder** (which turns checked code into a program) both decided "does this line ever finish?" and "do we know exactly what type this is?". Think of two referees with slightly different rulebooks. Wherever they disagreed, the checker said "fine" and the builder said "can't".

Decision 35 gives the question to one referee. The checker decides once, writes its answer down, and the builder only reads it. For example, after this line nothing else in the block can run:

```text
let path = todo();     // never finishes: there is no value yet
Console.Print(path);   // so this never runs, and the compiler knows it
```

And when a type can't be worked out, the checker now says so at the exact spot, with the fix:

```text
error[C0234]: can't tell the full type of this value: it's `List<_>`
  = note: give it a type first, as in `let xs: List<int> = [];`
```

It was not right the first time. A fresh reviewer wrote about 240 small test programs and found the new code wrong in both directions: too strict in some places, too loose in others. One of the fixes for that then caused a new bug, which the fuzzer caught in every single run. After those were fixed, seventeen runs of 60,000 programs each came back with nothing to report, and the fuzzer now runs by itself every day.

The lesson: when the same kind of bug keeps coming back, stop fixing bugs and look for the reason there are two answers to one question.

## Where things stand

As of 2 December 2026:

- Three phases are finished and the fourth of fourteen planned phases is eight-ninths done.
- The one milestone left in Phase 3 is the scoreboard of AI models writing Cairn.
- What works: the language's core, its data, tests, the formatter, the playground, editor support and the agent tools.
- What doesn't yet: programs spread over several files, talking to the network, enforced permissions and the AI library. The compiler will check code that uses these and tell you which phase will run it.

## What to take from this

If you're new to building software, a few habits in this story are worth copying, whatever you build:

- **Write the decision down, with the options you didn't pick.** Five days later you won't remember why. A month later nobody will.
- **Check work with someone who didn't do it.** The reviews found things every single time.
- **Say what isn't done.** "Untested" on a label is more useful than silence.
- **When the same kind of bug keeps appearing, build a tool to find it** instead of finding each one by hand.
- **When patching stops working, stop patching.** Set the attempt aside and design the fix.

## Words used on this page

| Word | Meaning |
|---|---|
| Agent | An AI model that can run tools and work through a task in steps |
| Benchmark | A timed test of how fast something runs |
| Branch | A separate line of work in git that doesn't disturb the main copy |
| Checker | The part of a compiler that finds mistakes before a program runs |
| CI | A computer that builds the project and runs its tests on every change |
| Commit | One saved change in git, with a message |
| Compiler | A program that translates source code into something a computer can run |
| Corpus | A collection of small programs stored with what the compiler should say about each |
| Decision record | A short document: the question, the options, the choice and why |
| Diagnostic | An error or warning message from the compiler |
| Error code | A fixed number for one kind of mistake, such as C0113 |
| Formatter | A tool that tidies code's spacing so everyone's looks the same |
| Fuzzer | A program that generates huge numbers of odd inputs to find bugs |
| Garbage collector | A helper that frees memory a program no longer uses |
| Language server | The helper program that gives an editor error squiggles, types and rename |
| Lexer | The part of a compiler that cuts text into words and symbols |
| MCP | A standard way for an AI agent to call tools |
| Milestone | A checkpoint inside a phase, with a clear "done when" |
| Panic | A program stopping itself because of a bug |
| Parser | The part of a compiler that works out the structure of the code |
| Permission | A declared right to touch something outside the program, such as the network |
| Phase | One big stage of the project's plan |
| Pull request | A proposal to merge a branch's changes, which someone else approves |
| Release | A numbered version people can download |
| Repository | The project's folder of code and its history |
| Sandbox | A sealed box a program runs in, with only the doors its host opens |
| Seed | The starting number for randomness; the same seed gives the same result |
| Spec | The written description of exactly what the language is |
| Test | Code that checks other code |
| WebAssembly | A compact program format that browsers and servers can run |
