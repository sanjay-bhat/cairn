# How Cairn got here, explained for new developers

So you want to know how a programming language gets built. Bold. Most people get through life without asking, and they sleep fine. This is the story of the first five days of one: Cairn. You don't need to have built a language, or to speak fluent jargon. Every scary word is explained the first time it shows up, and there's a [cheat sheet](#words-used-on-this-page) at the end for when your brain taps out.

Nothing here is made up. It all comes from the project's own records, which is more than most origin stories can say. If you want the straight-faced version with every option that was weighed, read [the record for experienced developers](expert.md). If you'd rather look at pictures, no judgement, read [the story](story.json).

## The short version

Cairn is a new programming language for building AI software. Yes, another language. The world had only a few thousand, so clearly there was a gap. Its makers wanted three things, and they wanted all three, because apparently picking two is for quitters:

1. It should look familiar, so people can read it on day one without a decoder ring.
2. It should be hard to write bugs in, for people and for AI models that write code. (Both are very talented at bugs.)
3. A program should only be able to touch what it says it touches, so you can run code you didn't write (or that an AI wrote thirty seconds ago with total confidence) without breaking into a cold sweat.

Between 28 November and 3 December 2026 the project wrote the language down, built a working version of it, built the tools around it, and then, in a move that is either wisdom or self-harm, built a machine whose only job is to prove the project wrong. Along the way it made 37 written decisions. This page walks through them in order. Buckle up.

## First, what is a programming language made of?

A few words the rest of the page needs. Eat your vegetables first; the explosions come later.

**Source code** is the text a programmer writes. Here is a whole Cairn program:

```cairn
let name = "Cairn";
Console.Print($"Hello from {name}!");
```

A computer can't run that text directly. Computers are extremely fast and extremely dim: they need everything spelled out in a format no human would enjoy. A **compiler** is a program that translates source code into something a computer can run. Cairn's compiler is called `cairn` (weeks of brainstorming, clearly), and it is itself written in another language, Rust. Yes, you need a language to build a language. It's turtles all the way down.

A compiler works in steps, like an assembly line where every station is a pedant:

1. The **lexer** cuts the text into words and symbols, called tokens: `let`, `name`, `=`, `"Cairn"`, `;`.
2. The **parser** works out the structure: "this is a `let` that gives `name` a value".
3. The **checker** looks for mistakes before the program ever runs: a misspelt name, a number used where text is needed. Think of the friend who reads your message before you send it and says "you sure about that?".
4. **Code generation** writes the output the computer runs.

What the compiler says when it finds a mistake is called a **diagnostic**: an error message, usually with the line it happened on. It's the compiler's way of saying "I'm not mad, I'm just disappointed".

Cairn's compiler doesn't write code for one kind of chip. It writes **WebAssembly** (Wasm for short), a compact format that every modern browser can run, and so can servers. WebAssembly runs inside a **sandbox**: a sealed box where a program can only reach the outside world through doors that whoever runs it chose to open. Remember that sealed box. It turns out to be the heart of Cairn's design, and yes, there will be a quiz.

## Day one: writing it down before building it

*28 November 2026. Decisions 1 to 12.*

Here's the plot twist: the project's first step wasn't code. No heroic all-night hacking, no energy drinks. It was paperwork. Specifically a **specification** (spec for short): a written description of exactly what the language is. Alongside it came ten example programs that had to agree with the spec, and a set of **decision records**. A decision record is a short document that says: here was the question, here are the options we looked at, here is the one we picked, and here is why. Nobody is allowed to rewrite one later. No quietly editing history to look smarter. If the project changes its mind, it writes a new record that replaces the old one, and both stay, bad ideas included. That is why this history can be told at all, and why it's occasionally embarrassing.

Twelve decisions were made that first day. Twelve! Some people can't pick a lunch. The big ones:

### What is Cairn for? (decision 1)

AI software. That means two things: programs that call AI models, and code that AI models write. It does *not* mean the heavy maths of training a model; that stays in Python, and Cairn is not picking that fight. Know your battles.

### What does it look like? (decision 2)

Cairn borrows its looks from C#, a language millions of people already read, and its safety rules from Rust, a language famous for catching mistakes early and for being smug about it. Stealing from the best is a time-honoured engineering tradition. Two examples of those rules:

**No `null`.** In many languages any value might secretly be "nothing" (`null`), and using it crashes the program, usually at 3 a.m., usually in front of a customer. Its own inventor called it his billion-dollar mistake, which is one way to get on the scoreboard. In Cairn, a value that might be missing has a different *type*, written with a question mark, and the checker makes you deal with the missing case. If you write `null` out of habit (old habits die hard), the compiler doesn't just slap your hand. It tells you what to write:

```text
error[C0113]: Cairn has no `null`
  --> errors/C0113-null.crn:2:21
   |
 2 | let name: string? = null;
   |                     ^^^^ absence is `None`
help: use `None`
```

That `C0113` is an **error code**: every kind of mistake has a number that never changes, so people and tools can look it up. The last line is a **fix**: the compiler doesn't only complain, it offers the correction, in a form a tool can apply automatically. A critic who also does the work. Rare.

**Nothing forgotten.** When your code handles several cases, the checker makes sure you covered them all. Forget one, and it names it, loudly, like a teacher reading out who didn't hand in homework:

```text
error[C0209]: `match` doesn't handle `Empty`
```

### Where does it run, and who cleans up? (decisions 3, 10 and 11)

Programs use memory, and something has to give memory back when it's no longer needed. Some languages make the programmer do it by hand (fast, and about as safe as juggling chainsaws). Others have a **garbage collector**: a helper that finds memory nobody is using and frees it. Cairn uses the garbage collector that is already built into browsers and other WebAssembly hosts, so it doesn't have to ship its own. Why buy a cow when the browser hands out free milk?

The project looked at other ways to run programs (turning them into the chip's own instructions, or into JavaScript, or building a private engine) and showed each the door. WebAssembly won because of the sandbox. Told you there'd be a quiz.

### What can a program touch? (decision 5)

This is Cairn's signature idea, the one it would put on the album cover. A function that reaches outside the program has to say so, with the word `uses`:

```cairn
async Result<Order, NotFound> GetOrder(string id) uses Net { ... }
```

`uses Net` means "this function talks to the network". A function with no `uses` can only calculate. The compiler checks this, and the sandbox enforces it: a program that never said `uses Net` isn't given a door to the network at all. These are called **permissions** (or capabilities).

Why does it matter? Because today people run code they didn't write all the time, including code an AI wrote a minute ago while sounding very sure of itself. That's a bit like eating gas-station sushi because the label looked confident. With permissions you can read one line and know the worst a piece of code could do.

Now the fine print, which the project itself insists on saying out loud instead of hiding in size-six font: today the compiler only *reads* the word `uses`. It doesn't yet check that a function sticks to what it declared, and the part that *enforces* permissions when a program runs isn't built either. Both are planned for a later stage. So right now there's a sign on the door that says "members only", and no bouncer. (What keeps programs contained in the meantime: they are only handed a way to print.) Everybody knows, nobody is pretending otherwise.

### The smaller ones

- Code written once to work with many types, such as a list that can hold numbers or names (programmers call this **generic** code), is compiled into a separate copy for each type it is used with. That is one way of doing it to build and test, not two, because one is plenty of rope (decision 4).
- Text follows the same rules as C# and JavaScript (decision 6).
- There is a **size budget**: hard limits on how big Cairn's output may be, checked automatically, so it can't quietly bloat like every other piece of software you own (decision 7).
- Libraries will be fetched from git, the tool programmers already use to share code (decision 8).
- Cairn files end in `.crn` (decision 9). Vowels are for languages with bigger budgets.
- Editors will be supported through one shared helper program (decision 12).

## Days one and two: building the compiler

*28 to 29 November. Decisions 13 and 14.*

The work was split into **phases** (big stages) and each phase into **milestones** (checkpoints with a clear "done when"). Phase 1 had four milestones, and they follow the compiler's steps from earlier: read the text, check it, generate WebAssembly, then make it fast to re-check.

By the end of Phase 1 the compiler could run programs made of numbers and logic. Not yet the famous beginner's exercise Two Sum, though: that needs lists, and lists weren't built until Phase 2. The plan had promised Two Sum in Phase 1. Oops. The project wrote down that the plan was wrong and moved the goal, instead of pretending. Admitting a mistake in writing: a move so rare in software it should be in a museum.

Two decisions came out of this phase:

**The compiler writes WebAssembly itself, and checks its own work (decision 13).** Before saving any output it runs a validator over it. If the output is bad, that is reported as the compiler's own bug, not left for the user to trip over later. It marks its own homework, and it's a harsh marker.

**A memory for answers, and a wall of examples (decision 14).** The compiler remembers what it worked out about each file, so asking twice costs nothing. This matters later, when an editor asks about your file many times a second. The same decision started the **test corpus**: a folder of small programs, each stored next to exactly what the compiler should say about it. A **test** is code that checks other code; the corpus is hundreds of them. Every error code has a program that triggers it. Writing the corpus found seven bugs in the compiler straight away. Seven. The paint wasn't dry. Humility arrives early in this business.

### Checking the checker: independent reviews

Most of Cairn's commits name an AI model as co-author beside the project's maintainer (the person who owns the project and makes the final calls), and the record says the first three phases were "checked mostly by agents". An **agent** here means an AI model that can run tools, write files and work through a task in steps.

So how do you trust work done mostly by robots? Great question, gold star. The project's rule: after every milestone, a *different* agent, one that saw none of the work being done, reviews it and tries to break it. The second milestone was reviewed three times before it was accepted, because third time's the charm. You'll see what these reviews kept finding in a moment. Spoiler: it rhymes with "hugs".

## How changes get in: branches and pull requests

Housekeeping time. It's dull, it matters, we'll be quick. Programmers keep their code in **git**, which records every change as a **commit** (a saved step with a message saying what it did). The shared copy lives on GitHub, in a **repository**.

Work happens on a **branch**: a separate line of work that doesn't disturb the main copy. Cairn's main copy is the branch called `main`. When work on a branch is ready, its author opens a **pull request**: a proposal that says "please merge these changes into `main`", which someone else can read and approve.

Cairn's rules about this changed a few times in its first three days (finding your feet is allowed), and since 30 November they have been strict, as in no-exceptions-not-even-for-the-robot strict: nothing gets into `main` without a pull request that the maintainer approves, and automatic checks must pass first. Those automatic checks are called **CI** (continuous integration): a computer that builds the project and runs every test on every change. Each merge into `main` also produces a **release**, a numbered version people can download. On 2 December the newest was 0.0.33. Five days old and already on version 0.0.33. Somebody has a hobby.

## Days three and four: real data

*30 November to 1 December. Decisions 15 to 23.*

Phase 2 taught the compiler about data that lives in memory: records (a bundle of named values), lists, maps (look up a value by a key), and functions you can pass around like values. At the end, Two Sum finally ran. Better late than never:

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

Notice the `?` after `(int, int)`: this function might find no answer, and its type says so up front. No surprises, no "well, technically". If only people came with that label.

Each new kind of data forced a question the spec hadn't answered, because no plan survives contact with reality, and each answer became a decision record. A few, in plain words:

- **What does a value look like when you print it? (decision 15)** Like the code that would create it: `Point(X: 1, Y: 2)`. You could paste it back into a program. That is easy for a person to read and easy for an AI to read.
- **When are two things equal? (decision 15)** Two pieces of data with the same contents are equal. Two objects that can each change over time are only equal to themselves. Philosophy students, form an orderly queue.
- **How do you make sure an object is fully set up? (decision 17)** Set every field at the top of its constructor (the code that creates it), in plain statements. A simple rule the compiler can check, which closes the last way a "nothing" value could sneak in. `null` tried the back window. It was nailed shut.
- **What can a list do? (decisions 18 to 20)** The project wrote down every operation, mostly with C#'s names because that is what people and AI models reach for first. Until then, the checker had accepted *any* name after a list, right or wrong. You could have written `list.DoMyTaxes()` and it would have nodded along. Awkward.
- **What if text isn't a number? (decision 21)** Turning `"12"` into `12` gives back a maybe-number, never a crash. Ask it to turn `"banana"` into a number and it shrugs politely instead of setting the building on fire.
- **Sharing bytes with JavaScript (decisions 22 and 23).** For images and other big blocks of raw data, Cairn got a special kind of memory that JavaScript can see without copying. The first design had three problems that showed up on its first day, so a second decision fixed them the same day. Back to the drawing board before dinner. Decisions being revisited quickly is normal, and the record shows it, warts and all.

In the middle of this, one decision stopped staring at its shoes and looked at the horizon.

### Designing for AI as a user (decision 16)

The maintainer asked: what do AI agents need from a language that people don't? (Besides supervision.) Four answers were chosen:

1. **Holes.** Let an agent write `todo()` wherever it hasn't decided yet, and have the compiler say what belongs there.
2. **A way to ask the compiler questions.** An agent can't see an editor's pop-ups, so give it a direct line.
3. **Budgets.** An AI program can spend real money on every model call, and it has no idea what rent costs. Let whoever runs it set a limit.
4. **Record and replay.** AI programs give different answers each run, which makes bugs hard to reproduce. Record everything a run touched, and you can play it back exactly.

The first two were built in Phase 3. The last two are planned for later.

## Day four: the tools around the language

*1 December. Decisions 24 to 31.*

A language is more than a compiler, the same way a restaurant is more than a stove. Phase 3 built what surrounds it, all dated the same day, because sleep is apparently optional:

- **`cairn test` (decision 24)** runs the tests written inside your program. Each test starts from a fresh copy of the program, so one test can't spoil another.
- **`cairn fmt` (decision 25)** is a **formatter**: it tidies spacing and indentation so everyone's code looks the same. It has no settings to argue over, which has saved more friendships than therapy, and it checks that it changed nothing but spaces.
- **The playground (decision 26)** is a web page where you type Cairn and run it. The party trick: there is no server. The whole compiler was itself compiled to WebAssembly and runs in your browser. What you type never leaves your computer. No cloud, no "we value your privacy" banner, nothing.
- **Benchmarks (decision 27).** A **benchmark** is a timed race. The same programs were written in Cairn, TypeScript and Rust and run in the same engine. If a change makes Cairn more than 10% slower, CI refuses it. You shall not pass, and no, it doesn't care that you worked hard.
- **The language server and editor packages (decisions 28 and 29).** A **language server** is the helper that gives a code editor its red squiggles, pop-up types and "rename everywhere". Cairn built one, plus the small packages that plug it into editors. Here the project was honest again: the plan said nine editors, five were actually tested by running them, and the other four are labelled "untested" in plain sight. Calling a spade a spade. Refreshing, slightly terrifying.
- **A font (decision 30).** Code on the website is shown in JetBrains Mono, after its licence was read to be sure that was allowed. Yes, somebody read a font licence. On purpose. Heroes walk among us.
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

With three phases built, the maintainer finally asked the question you're supposed to ask first: what is all this actually *for*? The answer, in one line:

> The language your model writes and your product can safely run.

"Your model writes" is the first half: AI models should be able to write Cairn correctly. "Your product can safely run" is the second: thanks to permissions, you can run that code without fear. The decision adds a rule of honesty: never show that line without also saying what works today, because the second half isn't fully true until permissions are enforced. A slogan with a mandatory asterisk. Marketing departments everywhere just fainted.

Then the plan was re-read against that line, and it had weaknesses. Nobody had *measured* whether models write Cairn well. Everyone just sort of assumed, and you know what they say about assuming. And, in the record's own words, speed had outrun checking: three phases built in days, with the reviews repeatedly finding the same kind of bug. Moving fast, breaking things, then being surprised things are broken. So the plan gained two things before moving on: a bug-hunting machine, and a public scoreboard of how well AI models write Cairn.

## Day five: the machine that hunts bugs

*2 and 3 December. Decisions 34 and 35.*

The bug the reviews kept finding was this: a program that the checker said was fine, which then failed in the next step. For an AI agent that is the worst kind of bug, because it trusts "no errors" and then gets stuck. It's a green light with a brick wall right behind it.

Finding these by hand doesn't scale, and it's boring, so the project did what any reasonable mad scientist would do and built a robot to do it. That robot is a **fuzzer**: a program that makes thousands of slightly broken programs and feeds them to the compiler to see what goes wrong. Cairn's fuzzer takes every real program in the repository and changes it a little at random: swaps a name, drops a line, moves a piece. A toddler loose in a library, but a very thorough toddler. Then it holds the compiler to five promises. The main one: *if the checker says no errors, the program must build.*

Randomness needs a starting number, called a **seed**. The same seed always produces the same programs, so when the fuzzer finds a bug it prints the seed, and anyone can make that exact bug happen again. Chaos, but with a receipt.

What happened? Oh, it was a bloodbath:

- While it was being built, the fuzzer ran about 75,000 programs and found about 35 bugs. Ten kinds turned up in the first four seconds. Four. Seconds. Barely time to say "I'm sure it's fine".
- A reviewer then noticed it only came back clean on the one seed it had been built with. Other seeds found about 20 more. It had been passing the one exam it had memorised the answers to.
- Run at full size (60,000 programs per seed), four more rounds found about 30 more, including one that had already been released. Into the wild. With a version number and everything.

And it still wasn't clean. In the last round half the seeds came back with nothing, but two attempts at a deeper fix made things worse (the classic "hold on, I can fix this" followed by more smoke) and were set aside on a separate branch instead of being merged. The project's notes say the remaining problem "needs designing, not patching". The next section is what that design turned out to be.

The same milestone made crashes easier to understand. When a Cairn program stops because of a bug (a **panic**), it now says exactly where, instead of dying mysteriously like a character in a detective novel:

```text
panic: index 5 is out of range for a list of 3
    at Third (lists.crn:3:16)
    at Outer (lists.crn:8:16)
    at main (lists.crn:14:18)
```

### One answer instead of two (decision 35)

Fixing the fuzzer's finds one at a time was not ending. Each round fixed a few and the next round found a few more. Whack-a-mole, except the moles had unionised. So the question changed from "what is this bug?" to "why do these bugs keep coming?".

The answer: two parts of the compiler were each answering the same two questions on their own. The **checker** (which reads your code and reports mistakes) and the **builder** (which turns checked code into a program) both decided "does this line ever finish?" and "do we know exactly what type this is?". Think of two referees with slightly different rulebooks, both blowing whistles. Wherever they disagreed, the checker said "fine" and the builder said "can't", and the poor program stood in the middle wondering who to believe.

Decision 35 fires one referee. (Well, takes away its whistle.) The checker decides once, writes its answer down, and the builder only reads it. For example, after this line nothing else in the block can run:

```text
let path = todo();     // never finishes: there is no value yet
Console.Print(path);   // so this never runs, and the compiler knows it
```

And when a type can't be worked out, the checker now says so at the exact spot, with the fix:

```text
error[C0234]: can't tell the full type of this value: it's `List<_>`
  = note: give it a type first, as in `let xs: List<int> = [];`
```

Was it right the first time? Ha. No. A fresh reviewer wrote about 240 small test programs and found the new code wrong in both directions: too strict in some places, too loose in others. An impressive double. One of the fixes for that then caused a new bug, which the fuzzer caught in every single run: nine out of nine, a perfect score in the wrong direction. After those were fixed, seventeen runs of 60,000 programs each came back with nothing to report, and the fuzzer now runs by itself every day, like a very suspicious rooster.

The lesson: when the same kind of bug keeps coming back, stop mopping the floor and go turn off the tap. Look for the reason there are two answers to one question.

### Somebody tries to break in, on purpose (decision 36)

Then the maintainer said the two words that ruin every engineer's afternoon: "what about security?". So a fresh reviewer was sent in with one job: break things.

It could not get a Cairn program out of its sandbox, and found no passwords lying around in the project's history. Good. It did find three tiny files that could knock the compiler flat. The best one was a type followed by 300,000 question marks, which is the programming equivalent of defeating a bank vault by asking "are you sure?" until it faints. Each is now a normal error message with a number in it.

It also caught the project in a fib. The documentation said the compiler *checks* permissions today. It doesn't; it just reads the word `uses` and nods. That is corrected everywhere, which is what the rule of honesty from decision 32 is for.

And the encryption question got an answer, as decision 36: **don't write your own**. Encryption is the one area of programming where being clever gets people hurt. Every browser and server Cairn runs on already ships encryption that experts have spent years attacking, so Cairn will hand the job to that, and wrap it so it is hard to hold wrong:

```cairn
let sealed = await key.Seal(note.ToBytes());   // lock it
let plain  = await key.Open(sealed)?;          // unlock it, or get an error. Never half of it.
```

A key can't be printed (it shows up as `AeadKey(***)`), and there are no dials to set wrong. It isn't built yet: it needs parts of the language that arrive in later phases. The design is written down so nobody improvises it later, because improvised encryption is how you end up in the news.

### Errors you can't lose down the back of the sofa (decision 37)

Cairn has no exceptions, the things other languages throw when something goes wrong. A function that can fail hands back a `Result` instead: either `Ok` with the answer, or `Err` with what went wrong. Honest, and it only works if somebody actually reads it.

Until decision 37, nobody had to. This compiled without a peep:

```cairn
Save(note);   // if saving failed, the error went straight in the bin
```

That is the one line every AI model is most likely to write, because in the languages they grew up on, a failure shouts by itself. In Cairn it whispers, and then it's gone.

Now the compiler speaks up with a warning, C0238, and says how to keep the error: pass it on with `?`, deal with it with `match`, or write `let _ = Save(note);` to say "yes, I'm throwing this away, on purpose, with my eyes open". The idea was borrowed from Rust, which has been nagging people about exactly this for years. Good artists copy; good compilers copy warnings.

An `Option`, the "maybe nothing" type, gets no such warning. Ignoring one is usually fine: `list.RemoveLast();` throws the removed item away and nobody minds. A warning that cries wolf every day trains people to ignore it, which is worse than no warning at all.

## Day five, late: the robots sit an exam

*3 December. Milestone 9, the last of Phase 3.*

Cairn's whole pitch is "the language your model writes". Saying that is easy. Proving it means handing AI models some Cairn homework and marking it, with no peeking. So that's what happened.

A **benchmark** is a test you can run again and again to compare things fairly. This one works like an exam. Each model gets a **primer**, a short crib sheet: a page of rules, then the two chapters of the spec on how Cairn is written and how its types work. Then it gets a task ("add up the even numbers", "find the shortest way through a maze", up to a small calculator). It writes an answer, and **hidden tests** it has never seen decide whether the answer works. Wrong? It's told what the compiler or the tests said, and gets another go, up to four.

Some exam candidates cheat, so the marking had to be cheat-proof. An independent reviewer was told to break it, and did, within the hour. A model could write its own fake `Assert` (the thing tests use to check answers) that agrees with everything. The fake now gets caught, and two tests that must fail are slipped in to catch any trick nobody thought of.

The candidates were five **open-weight** models: ones anyone can download and run, which makes them cheap, and means anyone can repeat the exam. From China came DeepSeek, Qwen, Kimi and GLM; from America, Reflection AI's Beam. Total budget: ten dollars. Ten. A crisp tenner.

The results:

- 480 answers marked. 471 right first time, which is 98.1%. All 480 right in the end.
- The cheapest right answer cost under half a cent (Beam). The dearest cost about five cents (Qwen, who thinks very, very hard, once for 20 minutes about a calculator).
- Spent: $9.00 of the $10. Nobody had to sell a kidney.

Lovely news for Cairn. Useless as a ranking: when everyone aces the exam, the exam was too easy. Harder questions are next.

The few wrong answers were the useful part. They were habits from other languages: a C# **cast** like `(long)x`, which Cairn writes `long(x)`; Rust's `pair.0`, where Cairn takes the pair apart instead; forgetting the `()` that calls a method. The compiler used to answer these with grumbles like "expected `)`". Now it says exactly what to write instead, so the next model gets it right on the second try.

### Report cards from now on

The same day, a new rule: from Phase 4 on, every phase ends with two report cards, each written by a fresh AI that had no part in the work. One is a **security audit**, an organised attempt to break in. The other is a score out of 100 for "how far is Cairn from being something a big company would build its AI products on?", with the same marking scheme every time so the scores can be compared.

A baseline was taken straight away, for Phase 3: **28 out of 100**, "for early adopters and side projects". Honest, and about right for a language whose permissions and AI library are still designs on paper. The scorer also tried fifty of LeetCode's hard puzzles: 44 can be solved in Cairn today. The other six need things Cairn doesn't have yet: bit-twiddling operators, and random numbers.

## Day six: can I speak to the manager?

*4 December. A small piece of Phase 4, done ahead of time.*

Picture an AI coding agent stuck on an error. It reads the message. It changes something. It checks again. Same message. It changes something else. Same message. It's the programming version of pushing a door marked "pull", over and over, with growing conviction.

Cairn's tool server for agents, `cairn mcp`, now notices. It counts, for each error, how many **edits** near it (within three lines) have failed to fix it. After three, it marks the error **stuck**, and adds a note telling the agent, more or less, "this isn't working: call the manager".

The first version counted every edit to the file, and the independent reviewer caught it out straight away: an agent fixing errors one at a time from the top saw the last one, which it hadn't even looked at yet, called stuck. That's like being told off for a mess in a room you haven't walked into. So now only edits near an error count. Each error is followed by its place, which moves when lines are added above it. The message isn't part of it, because an agent trying `Length`, then `Size`, then `Count` gets a different message each time and is very much stuck on the same thing.

The **manager** is a new tool, the server's ninth (decision 38). Ask it about the stuck error and it hands over everything at once, instead of making the agent dig:

- the compiler's own fix, tried on a copy of the agent's file, with the line before and after, and whether that actually makes the error go away;
- what the error means, in words;
- a small program that causes the same error, and the same program fixed;
- the exact part of the **spec** (the rulebook for the language) that the rule comes from, quoted.

That last one needed some groundwork. Until now, the list of error codes said what each error meant but not where the rule was written. Now every code points to its section of the spec. A test checks that every pointer leads somewhere real. Six codes point nowhere on purpose: they're the compiler's own limits (a file over 2 MB, say) or its own mistakes, and no rule of the language covers those.

Despite the name, this manager isn't a person or another AI. It's the compiler's own documents, handed over in one go. It never changes the agent's file; the agent still decides what to do. A good manager, like a good mentor, shows you the answer and lets you type it.

## Day six, later: past the edge of the file

*4 December. Phase 4 begins, with thinking before typing.*

Phase 3 is done and merged, so the sign on the door now says **Phase 4: runs everywhere**. Its plan has eight milestones. But the first job wasn't code. It was four decisions that everything after them stands on, because pouring a foundation twice is expensive and embarrassing. For each one, two or three options were written out with what each would cost, one was recommended, and the maintainer chose.

### Programs with more than one file (decision 39)

Every Cairn program so far has been a single file. That's fine for a puzzle and hopeless for real work: nobody wants a 40,000-line file, least of all the person scrolling it.

So Cairn gets **projects**. A project is a folder with a small settings file called `cairn.toml` in it. Inside, **a folder is a namespace**, which is a named group of code. Files in the same folder can use each other's code with no ceremony at all. To use code from a different folder, a file says so once at the top:

```cairn
using Acme.Orders;
```

Other languages make every file list exactly what it borrows from which other file. That's a lot of lines to keep true, and AI models get those lines wrong all the time. Cairn went the way C# and Go do: fewer lines, fewer ways to trip.

Three smaller rules came with it:

- **Three settings for who can use a piece of code, and each word means one thing.** `private`: only this file. Nothing written: the whole project. `public`: other packages too.
- **If two folders both have something called `Parse` and you opened both, the compiler stops and asks which you meant.** It never quietly picks one.
- **Only one file, the entry file, actually runs code**, and no other file can reach into it. The others just define things. So there's never a mystery about which file ran first. Whole careers have been lost to that mystery.

### A type nobody else can forge (decision 40)

Say your program has an `Email` type, and the code that makes one checks there's an `@` in it. Lovely. Now another file, perhaps written by an AI at 3 a.m., writes `Email("definitely not an email")` and skips the check entirely. Your careful type is now a wrapper around nonsense.

Decision 40 adds one word, **`opaque`**. An opaque type is a locked box to every file except the one that declares it. Other files can hold the box, pass it around, compare two boxes and print one. They can't make one or look inside. The only way to get an `Email` is to ask the file that owns it, and that file checks. A value that was checked once stays checked, and to be sure of that you read one file, not the whole project. Trust, but verify; or better, make it impossible not to.

The same decision gives every file an **interface**: a summary of what it offers, with the working parts left out. Nobody writes it; the compiler makes it on request. An AI agent can then read a few hundred words of summary in place of a few thousand lines of file, which is the difference between reading the menu and inspecting the kitchen.

### How a function says "no" (decision 41)

When a function can't do what you asked, it has two honest options. It can hand back an answer that might be empty (an `Option`), which the compiler makes you deal with. Or it can **panic**, which stops the whole program on the spot.

Until now, which functions did which was decided one at a time, and you had to just know. Models don't just know. They guess, and a wrong guess is a crash.

So now there's a rule, and it's in the names:

- **A question never panics.** `First()`, `Find()`, `Get()`, `Parse()`: each hands back an answer that might be empty.
- **A promise panics if you break it**, and there are only four kinds you can write, all easy to spot: square brackets (`list[5]` promises there *is* a number 5), any name ending in `At`, arithmetic that overflows, and the word `Unwrap`. (There's a fifth nobody writes on purpose: running out of memory. No name can warn you about that one, in any language.)

Every promise has a question beside it. `list[5]` says "I promise it's there". `list.Get(5)` says "is it there?". Pick the one you mean.

To check the rule was true, every way the library can panic today was listed. A handful of functions were breaking it, and they'll be brought into line. (The first count was too low. More on that below.) The rule also says how the full list of the standard library gets decided: by building a real program in Cairn first, the maintainer's film recommender, and writing down what it actually needs. The proof of the pudding is in the eating.

### One letter of a word (decision 42)

Here is a line nearly every programmer and every AI model writes without thinking: `text[0]`, meaning "the first letter". In Cairn it didn't work. An early decision had ruled it out, the compiler half-allowed it anyway, and then refused to build it. In the robots' exam, one answer in 480 fell into exactly that hole, a parser checking for a space with `s[pos] == " "`, and the exam had been written to count such falls as the compiler's fault, not the robot's.

Decision 42 fills the hole: **`text[0]` is the first letter, as a string one character long.** There's no separate "character" type to learn, and `foreach (c in text)` walks through the letters one at a time. It's the way JavaScript does it, which is the language models have written most.

One honest wrinkle: some characters, emoji among them, take up two slots, so `text[0]` on a 🎬 gives you half an emoji. That was the price of an earlier decision that lets Cairn hand text to the browser without copying it. For when it matters, `Runes()` gives whole characters, emoji intact.

### Marking your own homework doesn't count

Before any of the four was accepted, a fresh AI with no part in the work was told to find the holes. It found twenty. None changed which option was picked, and all were in the details, which is where the devil famously lives:

- "Nothing else in the library panics" turned out to be false. `"ab".Repeat(-1)` panics today, for a start. The awkward part: the decision had used that exact call as its example of something that *doesn't*.
- The lovely `Email` example was written with `? :`, a piece of syntax Cairn doesn't have. The example of how to keep values valid was itself invalid.
- Two functions with the same name in different folders would have been handed to the browser under one name, which doesn't work.

All twenty were fixed, and then the same reviewer was sent back in and found eight more, smaller ones. One of those became a new word in the language: `private`, for code that only its own file may use. All of it was settled before the decisions were signed off. It's the same lesson as every day so far: check work with someone who didn't do it.

None of these four was built yet that night. They were decided, written into the spec, and first in the queue.

## Day seven: one program, many files

*5 December. Decision 39, built.*

The first of the four went from paper to working code in a day, in seven slices, each one tested and saved before the next began. Cairn programs can now live in more than one file. There's a sample to read: `examples/12-shop`, a tiny shop with four files in two folders and tests of its own.

Some of what that took:

- **Every name gets a full name behind the scenes.** You write `Find`; the compiler thinks `Acme.Orders.Find`, so two folders can each have a `Find` without a fight.
- **Editing one file doesn't re-check them all.** Each file is checked against a summary of the others, called an **interface**: what each declares, without the insides. Change the inside of a function and the summaries don't change, so no other file is checked again. A test counts.
- **Constants.** A `let` at the top of a file that isn't the entry file is a **constant**: a value the compiler works out itself, like `let Timeout: int = MaxRetries * 500;`. Nothing in that file ever runs. If the sum would overflow, or a constant needs itself to be worked out, you hear about it from the compiler, not from a crash at 3 a.m.
- **Who can see what is checked properly.** A `public` function can't hand back a type that isn't `public`, because whoever calls it couldn't even write that type's name. And nothing may be called `Acme` in a project called Acme, which would be like naming your dog "Dog" and then calling for him at the dog park.
- **Crashes point at the right file.** When a program in several files panics, every line of the report says which file and line: `at Total (src/orders/total.crn:2:12)`.
- **Forgot a `using`? It says so.** Use `Money` from a folder you haven't opened and the error says which folder has it, and offers the `using` line as a fix that an editor or an AI can apply in one go.

The milestone wasn't finished until someone who didn't build it had read it and tried to break it. A fresh AI spent half an hour doing exactly that and came back with eighteen problems. Two of them were the old favourite: a program the checker said was fine that then fell over when built. Another was about size: a project of a thousand files would have eaten more than 29 gigabytes of memory, which is more than most laptops have, and more than any laptop should be asked for. After the fix, the same thousand files take three and a half seconds. Every serious problem was fixed, each with a test that fails if it comes back, and the few small ones left over are written down where the next person will see them.

## Day seven, later: where the data lives (decisions 43 and 44)

*5 December. Two questions from the maintainer, answered with a little research and a choice of three options each.*

**Databases.** A **database** is where a program keeps its data between runs. Two things go wrong when AIs write code for one. They invent the names of tables and columns that don't exist, which in one study was behind more than eight in ten of the queries that wouldn't run at all. And now and then they delete everything, backups included, which has made the news more than once.

So decision 43 gives Cairn `Std.Db`, which speaks to two databases: SQLite, small enough to live inside the program, and Postgres, where most companies keep their real data. Queries are written in SQL, the language databases speak, and the compiler checks every one against the project's list of tables before the program ever runs. Ask for a column that isn't there and you get an error with the right name suggested, not a crash in front of a customer. A function that says it only reads can't sneak in a delete. A delete with no "where" (meaning: everything) won't compile at all. And every test gets its own fresh, empty database, so tests can't trip over each other's leftovers.

**A framework.** Decision 44 is about a **framework**: a ready-made skeleton for a kind of program, with fixed places for each part, as Rails is for Ruby. AIs love those fixed places, because "where does this go?" stops being a guess. Cairn will get one, for building AI services and agents. But it won't start yet. It will be pulled out of the first real application written in Cairn, in its own public repository, once Cairn has packages. Building the skeleton before anyone has built the house is how you get a lovely skeleton for a house nobody wants.

As usual, a fresh AI was sent to pick holes before anyone relied on the plan, and found fifteen. The best one: the example query in the decision itself wasn't valid Cairn, because it ran over several lines in a kind of string that can't. Another: the program was being handed the database's password, when the whole point is that the program should never have it. Now the host opens the database and the program only gets the open door.

Neither is built yet. Both are written into the plan.

## Day seven, night: walls and windows

*5 December. Decision 40, built.*

Two things a big program needs, both about what one file shows another.

**A wall.** Mark a type `opaque` and only its own file can build one or look inside it. Everyone else can pass it around, compare it, print it and call its methods, and that's all. So if the only way to get an `Email` is a function that checks for an `@`, every `Email` in the program has an `@`, and you can prove it by reading one file.

**A window.** `cairn check --emit interface` prints what a folder offers everyone else: the names and shapes of its functions and types, with none of the insides. An AI working on one part of a program reads that summary and never needs to open the other part's files, which saves it reading and saves you money.

And the editor tools grew up: jump to a definition in another file, find every use of a name across the project, and rename something everywhere in one go. Rename has a rule: all of it or none. It tries the change on a copy first, and if anything would break or change meaning, it refuses.

The reviewer earned its keep again. It found a rename that the tool accepted and that quietly changed what the program printed, because the tool had counted the right *number* of places and not checked they were the right *places*. It checks the places now.

## Day seven, last thing: two scouts and a shopping list (decision 45)

*5 December.*

The maintainer asked a big question: given what Cairn can do that other languages can't, what should it have? Two AIs were sent to find out, separately, so neither could copy the other's homework. One studied the people who build AI software and what trips them up. The other compared Cairn with a dozen other languages. Between them they came back with about seventy-five ideas, and nine of those they had both found on their own, which is a decent sign an idea is real.

Ten made the list. A few, in plain words:

- **Programs that survive a crash.** A long job (say, an AI handling a refund that needs a person's OK) can stop for days and pick up exactly where it left off. It works by replaying a recording of everything the job did.
- **Text from strangers can't give orders.** Anything that came from the internet, a file or an AI's reply gets a label saying so, and the rules can refuse it at the door: an email address that came from a web page can't be where the money goes.
- **Trying a new AI model safely.** Replay last week's real jobs with only the model swapped, and compare. Nothing gets sent, charged or deleted.
- **No paying twice.** Every payment carries a ticket number, so a job that restarts can't send the same one again.

Two of the ten were mistakes caught early, not new toys. The spec described how to ask an AI for structured answers in a way the two biggest AI companies would each have rejected or quietly weakened. Nobody had tried it yet, so nobody had noticed.

None of this is built. It is on the map, each piece in the phase where it belongs.

## Day seven, the small hours: four doors to the outside (decisions 46 to 49)

*5 December.*

Until now a Cairn program has been a clever hermit. It can think, sort, count and print, but it can't fetch a web page, wait for anything, or be used from another language. Milestones 5 to 7 change that, and before building them the maintainer was asked seven questions and picked an answer to each. Four records came out of it.

**Where it runs (decision 46).** A *host* is whatever runs the program: a browser, or a server program such as Node or Deno. The decision is to promise only JavaScript hosts for the first real release, and here's the part worth stealing: **a host goes on the list only when the project's own robots run a program on it, every time the code changes.** The record lists which versions other people say work, and labels them as hearsay. Trust, but verify; then only write down the verify. The same record gives programs a way to answer web requests, where the program never chooses the port it listens on. The host does. What a program can't name, it can't misuse.

**How it waits (decision 47).** Fetching a page takes time, and a program shouldn't freeze the world while it waits. In JavaScript, a *promise* is an IOU for a value that will turn up later. Browsers recently learned a new trick: pausing a WebAssembly program in the middle of what it's doing until a promise pays out. Cairn will use that trick and nothing else. The other way, having the compiler rewrite every waiting function into a little machine that remembers where it was, is the biggest feature the spec ever asked for, and it would have existed only for old browsers. The price is honest and written down: a program that waits won't run on a browser that can't pause. It is told so the moment it starts, not halfway through.

**Who is allowed to do what (decision 48).** Since Phase 1, a Cairn function has been able to write `uses Net` to say "I talk to the network". Nobody checked. (Nobody needed to: programs couldn't reach the network anyway.) From milestone 6 the compiler checks, and writing the rule down turned up a puzzle. This perfectly ordinary line hands a network-using function to `Select`, a library function that says it uses nothing:

```cairn
names.Select(n => Load(n))
```

The answer chosen: a function you pass to another function is *borrowed*. It gets called and handed back, never kept, and **whoever wrote the line pays for what it does**. If the function is going to be kept for later, its type has to say what it uses, in writing, like a library card. The same record covers *bindings*, the declarations that let Cairn call JavaScript. A binding must always say what it uses, because the compiler can't see inside JavaScript and won't take "trust me" for an answer.

Then a fresh reviewer, one who hadn't seen any of the work, went through all four records and found seventeen problems, seven of them serious. The first draft of the borrowing rule listed what you *couldn't* do with a borrowed function, and the reviewer found things the list forgot. The fix was to flip it: list what you *can* do, and everything else is off the table. A fence with a list of gaps is still a fence with gaps. The reviewer also found two sneaky ways for JavaScript to get round the permission rules, and both doors are now shut.

So a second fresh reviewer checked the repairs, and found one more gap in the brand-new fence: a borrowed function could still sneak out by being handed back from inside another function. Fixed again, and this time the rule is two lines long: you may call a borrowed function, or pass it straight on. That's it. Third time's the charm; nobody is betting money on it, which is why milestone 6 will turn each escape attempt into a test.

**Getting along with TypeScript (decision 49).** *npm* is where JavaScript and TypeScript programmers get their tools. Cairn's compiler will be there as a single WebAssembly file: nothing extra to download, and nothing that runs on your machine just because you installed it. A TypeScript file will be able to import a Cairn file directly. Values that cross over are copied into ordinary objects, and values coming back in are checked at the door: hand Cairn a string where it expects a number and you get an error naming the exact spot, before any Cairn code runs.

None of the four is built. They are the blueprints; the bricks come with milestones 5, 6 and 7.

## Day eight: a language that can spell (decisions 50 to 52)

*6 December.*

Until today you couldn't ask a Cairn string for its third letter. You had to slice out a piece one letter long, like cutting a single grape off the bunch with garden shears. Now `text[2]` works, the way it does in nearly every language anyone learned, and it got faster too: a test program that reads text one letter at a time went from about two and a half times slower than TypeScript to about one and a half.

**Sorting got smarter (decision 50).** Cairn could already tell whether two records were equal by looking at every field. Now it can put them in order the same way: first field first, then the next to break a tie. A list of films can just be told to sort itself.

**The library got written down (decision 51).** Every function the standard library offers is now in one list, each marked as a *question* (it can come back empty, and the type says so) or a *promise* (it can crash, and you can see that where it is written: brackets, a name ending in `At`, `Unwrap`). Three tests check that the compiler and the list agree, so the list can't quietly go out of date. It's a dull list. Dull is the point: nobody likes surprises from a library.

The list was set by a real program, not a wish list: the maintainer's film recommender, rewritten in Cairn. And here's the twist. To check the Cairn version, it had to give the same answers as an existing version written in Rust. Copying over the Rust version's data showed that the *Rust* version had been broken all along: it never read a single genre, keyword or actor, only each film's director. So the Rust version got fixed first, and the Cairn version now matches the fixed one on all 601 films tried (two of which the Rust version itself can't make up its mind about from run to run). Porting a program is a great way to find out what it actually does.

**Homework marked (decision 52).** Back on day seven, two AIs proposed about seventy-five ideas, and every one is owed a check of its sources before this phase ends. The first ten were checked. Two had shaky evidence: one quoted numbers its own sources didn't contain, and one was simply out of date. Four ideas made the cut anyway, because their core held up.

## Day eight, later: frogs (decision 53)

*6 December.*

Two requests from the maintainer, both for fun. First, emojis by name: write `"\:frog:"` in a string and you get 🐸, `"\:rocket:"` gets 🚀, using the same names GitHub and Slack use. Misspell one (`\:frogg:`) and the compiler suggests the three nearest. Second, every commit now starts with `🐸 Kermitted` by default, a little frog stamped on the project's history. Anyone can change it or switch it off, and the tool that numbers releases simply reads past it. Not every decision has to be serious.

## Day eight, later still: paying by the word (decision 54)

*6 December.*

An AI model doesn't read your code the way you do. Everything it looks at goes into its *context*, the text it is shown with each request, and you pay for every word of it, every time. An agent that reads three whole files to change one function pays for all three, and then pays again on the next request. The maintainer asked whether Cairn could do something about that.

Two things came of it. For AI agents writing Cairn, there's a new tool, `context`: point it at a function and it hands back just what changing that function needs (the function itself, the one-line descriptions of what it calls, and the places that call it), in about three hundred words for a typical function rather than a few thousand. Think of it as the difference between asking a librarian for the page you need and being handed the whole shelf.

For agents written *in* Cairn, which arrive later, there's a plan. A conversation gets a size limit. When it fills up, the oldest tool results are tidied away first, in one big sweep rather than a little at a time (more on why in a second), which needs no AI at all. After that the program is told, rather than Cairn quietly calling an AI to summarise the conversation, which is what some tools do. A summary costs money, and if the agent had read a dodgy web page, the summary could pass its instructions off as the conversation's own. Cairn would rather ask than be clever behind your back. It will also arrange each request so the AI provider can reuse the parts it has seen before, which the research says cuts the bill by 40 to 80 percent, and warn you when something like today's date at the top of a prompt spoils that. Reusing is also why the tidying happens in one sweep: every change to the start of a conversation means the provider has to read the rest of it afresh.

## Day eight, still going: retiring a name (decision 55)

*6 December.*

Code changes its mind. A function called `Total` turns out to need tax added, so a new one, `TotalWithTax`, takes its place. But the old one can't just vanish: other code, and other people's code, still calls it. So you put a polite sign on it: `[Deprecated("Totals now include tax.", use: "TotalWithTax")]`. Now every place that calls the old one gets a yellow warning saying why, and what to use instead, and `cairn fix` can switch them all over in one go when the swap is safe (same inputs, same output). It's a "this road is closed, take the bridge" sign, with the bridge already marked on the map.

C# programmers will reach for the word `[Obsolete]`, because that's what C# calls it. Cairn gently tells them it's `[Deprecated]` here, and fixes it.

## Day eight, still: guards and shapes (decisions 56 and 57)

*6 December.*

Two small bits of grammar. The first is for a pattern every programmer writes a hundred times a day: look something up, and give up early if it isn't there. Cairn now says it like this: `let Some(user) = users.Get(id) else { return Err(...); };`. Read it aloud and it says what it does: "let there be a user, or else leave". The `else` has to actually leave (return, stop the loop, crash on purpose), and the compiler checks that it does, so `user` always has a value afterwards. The maintainer picked this, Rust's way, over C#'s way of writing the same thing, because here the name appears exactly where it starts to exist.

The second is for taking lists apart by their shape: `[]` is an empty list, `[first, ..]` is "at least one, and call the first one `first`", `[.., last]` grabs the last. The two dots mean "any number of things here", and they deliberately don't give the leftovers a name. Naming them would quietly copy the list every time, which in a function that calls itself turns a quick job into a slow one without anyone noticing. If you want the rest, you write `xs[1..]`, and the copy is right there where you can see it.

And another stack of the research homework got marked: fourteen more ideas checked, seven adopted, one (a debugger) put back on the shelf for later.

## Day eight, last thing: fewer words (decision 58)

*6 December.*

The maintainer looked at the website and said it was "waaay too verbose, like it's a task trying to go through it". Fair. It had about 1,370 words on the front page, and the best part, the little mountain scene with its stack of stones, was hidden below all that text.

So the page got a haircut. The mountains are now the first thing you see. Each section says one thing, with one heading and one line, and shows it working; the rest is behind a click if you want it. Three new toys: the roadmap is now a climb up a ridge with a flag at "you are here", the claims are pebbles you can flip over to see the proof, and at the bottom there's a summit register that notes what you did on the way down the page (stones stacked, errors made and fixed). It's kept in your own browser and never sent anywhere.

And to stop the page growing back, a robot now counts its words on every change: 350 at most for the whole page. Right now it has 312.

## Day nine: telling tasks to stop (decision 59)

*7 December.*

A task in Cairn is a job running in the background: "go fetch this page" while the program gets on with other things. Until now a task, once started, ran until it was done, whatever happened around it. That is how you get a program still ordering pizza after the party was cancelled.

Now every task has a boss: the function that was running when it started. When the boss finishes, any of its tasks still running are told to stop, and the boss waits for them to actually stop before it leaves. A task told to stop doesn't crash; it tidies up and leaves, the same way a `return` does.

Three questions went to the maintainer, who picked the sensible answer every time. `Task.All` can now take a list and a function and run at most, say, 5 at once (`max: 5`), so a hundred model calls don't all hit the provider in the same second. If one of them fails, the rest are stopped, because there is no point paying for them. And `Task.Race` gives whichever finishes first and stops the others.

## Day nine, later: streams (decision 60)

*7 December.*

A stream is a list whose items haven't arrived yet: words coming out of a model, lines of a file, clicks. You loop over one with `await foreach`, and each turn of the loop waits for the next item.

The clever bit is that it's pulled. The code making the items only runs when someone asks for one, so it can never get ahead and drown the reader. Stop asking (leave the loop) and the maker is told to stop too.

Three more questions for the maintainer, three sensible answers again. A stream runs once, so looping over it twice gives you the rest, not a replay. A stream you walked away from is finished, not broken. And `Select` with a slow function (say, asking a model to summarise each line) waits for each answer before handing it on, so you get answers, not promises of answers.

## Day nine, last thing: the fifth milestone, checked by a stranger

*7 December.*

With streams in, the fifth milestone was built: programs that wait, on every kind of computer that runs JavaScript, checked on all of them by robots on every change. Then a fresh AI, which had seen none of the work, was asked to break it. It found fifteen ways, from a stream that two loops read at once (the program froze) to a batch of 1,400 tasks that overflowed Node's stack. That last one turned out to be Node's, not Cairn's: a three-line test with no Cairn in it did the same. Cairn now takes a breath every 256 tasks. All fifteen are fixed, and each has a test so it can't come back.


As of 5 December 2026, the state of the union:

- Phase 3 of fourteen planned phases is finished: all nine milestones, the robots' exam included.
- Phase 4 has begun. Its plan is written and its first four decisions are made (39 to 42). The first is built and released: programs spread over several files. So is the second: opaque types, printed interfaces, and editor tools that work across files. Databases and a framework are planned too (decisions 43 and 44), and ten more features have their places on the map (decision 45). The designs for hosts, waiting, permissions and npm are settled (decisions 46 to 49). The third milestone is built: strings you can index, records that sort, and the whole standard library written down (decisions 50 to 52). And emojis by name (decision 53), and a plan for keeping what AI agents read short and cheap (decision 54), a polite way to retire a name (decision 55), guards and list shapes (decision 56), and a shorter website (decision 58). The fourth milestone, small tools for agents, is built. One of the phase's small pieces, the manager for stuck agents, arrived early.
- What works: the language's core, its data, tests, the formatter, the playground, editor support and the agent tools.
- What doesn't yet: talking to the network, enforced permissions and the AI library. So, a few small things. The compiler will check code that uses these and tell you that it can't build it yet, which is the polite version of "not today".
- The first report card says 28 out of 100. Room to grow, as they say on report cards.

## Day nine, into the night: the permission slips get checked (decision 61)

*7 December.*

Since day one, a Cairn function has been able to write `uses Net` to say it talks to the network. And since day one, nobody checked. You could write `uses Net` on a function that adds two numbers, or leave it off one that phones home, and the compiler would nod along like a bouncer asleep on his stool.

The bouncer is awake now. Call a function that uses the network from one that doesn't say so, and you get error C0261, with the fix attached: the missing two words, written in the right place.

Waking him up turned up a small embarrassment. Fifty-one of Cairn's own test programs said `uses Console`, which isn't a permission and never was (printing is free). They had been wrong for days and nothing had noticed, which is rather the point of checking.

A few rules came out of the building, each one the strict choice, because loosening a rule later breaks nobody's program and tightening one does:

- A function you were only lent (see day seven) really can't be kept. Tuck it into a variable and the compiler says no, and offers to write `uses Nothing` on it, which is the promise that it does nothing sneaky and so is safe to keep.
- The code that builds an object, and anything that looks like reading a field, uses nothing. If making a thing needs the database, a function with a name does it and says so.
- Tests get a clock that doesn't tick, dice that always roll the same, recorded model answers and an empty database. Anything else, the test has to ask for by name: `[Allow(Net)]`.
- Say you need a permission and then don't use it, and you get a warning, with the fix that deletes it. No hoarding.

What isn't done yet: nothing in Cairn can actually reach the network. That comes next, and it arrives into a language that already checks who asked.

### And then the robot found a hole (decision 62)

Cairn has a program whose whole job is to break Cairn. It takes the test programs, scrambles them sixty thousand ways, and checks that the compiler keeps its promises. One promise: if the checker says a program is fine, it builds.

On its second night shift after the bouncer woke up, it found a liar.

Cairn lets you teach old types new tricks: `extend int { int Twice() => this * 2; }`, and now `3.Twice()` means something. Or it was supposed to. The checker had never actually looked those tricks up. Worse, the moment a program taught `int` anything at all, the checker stopped asking whether *any* trick on *any* built-in type existed. `3.DoTheLaundry()`? Sure, sounds plausible.

That was a white lie when it was only about typos. With permissions being checked it became a real one: a trick that reads the database could be called from a function that swore it touched nothing.

There were three ways out: ban the feature, add the hole to the list of known holes, or build the thing properly. The list of known holes is not allowed to grow, so: built properly. `3.Twice()` now checks, runs, and has to show its permission slip like everybody else. And `3.DoTheLaundry()` is an error again, as nature intended.

One rule came with it: you can teach `int` new tricks, and you can't un-teach it old ones. No redefining what `ToString` means for every number in the program. That way lies madness.

### Who signs the permission slip? (decision 63)

The bouncer checks that every function shows its permission slip. Fine. But a slip a program writes for itself is only half the story. Somebody has to actually say yes.

Most languages answer "whoever runs it, obviously": type the command and the program gets whatever it asks for. Sanjay picked the grumpier option. `cairn run` now grants nothing. A program that says `uses Net` is turned away at the door, before a single line runs, with the exact command to let it in: `cairn run --grant Net app.crn`. A project can write the same thing once in its settings file, `cairn.toml`, where it shows up in every code review.

Why so strict? Because otherwise an AI writes `uses Net`, a human types `cairn run`, and between them the program got the internet without anybody actually deciding it should. Now somebody has to.

Tests got the same treatment. They still get their pretend clock, pretend dice, pretend AI and empty database for free. A test that asks for the real network with `[Allow(Net)]` now also needs the run to grant it. If nobody does, the test sits this one out: it's named in the report with the flag that would run it, and it doesn't count as a failure. A contributor without network access can still run everything else.

The same goes for JavaScript libraries a Cairn program will soon be able to call: they get listed in `cairn.toml`, by name, or the program can't have them. That part arrives with the bindings themselves.

### Who takes out the trash? (decision 64)

Programs make garbage: little objects they use once and drop. Most languages hire a garbage collector, a janitor that wanders through memory every so often and sweeps up what nobody's using. Rust fired the janitor. In Rust you clean up after yourself, and the compiler checks that you did, which is a big part of why Rust is fast and a big part of why Rust is hard.

Sanjay asked the fair question: companies are switching to Rust partly because the janitor gets in the way when the building is huge. Every so often everyone has to stand still while he sweeps, and the unlucky requests caught in that moment are slow. Should Cairn fire the janitor too?

The answer: not without evidence. The janitor is a big part of why Cairn is easier to write than Rust, and that matters most for AI models writing code, which trip over Rust's clean-up rules more than anything else. Cairn already does the Rust thing for its heaviest stuff: big blocks of bytes get cleaned up the moment their block of code ends, no janitor involved (that was decision 23).

So the plan is to measure first. When Cairn can run a web server (soon), it races the same server written in Rust. If Cairn's slowest requests or its memory come out more than twice Rust's, and the janitor is the reason, then Cairn gets new tools to make less garbage in the first place. Sanjay leaned toward a stricter 1.5×, then picked 2×: Cairn is already slower than Rust at plain arithmetic for reasons that have nothing to do with garbage, and a bar that fails for the wrong reason sends you off to fix the wrong thing.

### The argument against Cairn, taken seriously (decision 65)

The same day, Sanjay sent over a video: the man who spent fifteen years defending PHP had rebuilt his famous PHP framework in Rust, in two months, with AI agents doing the typing. His point was blunt. Rust is hard for humans, but humans aren't writing the code anymore, so who cares? Take the speed.

That's Cairn's own pitch, flipped. Cairn says: the language AI writes should be easy to write correctly and safe to run. The video says: if AI writes it, just pick the fastest language and let the robots suffer.

You don't win that argument by arguing. So the plan is to race. Cairn's benchmark of AI models writing code will give the same tasks in Rust too, and publish how often each language comes out right first time. If the robots write Rust just as reliably, the page will say so, and Cairn will have some thinking to do.

Four smaller lessons came along. Measure the server against Rust on more than one number (speed, CPU, how long it takes to build). Measure what it costs to pass data between Cairn and JavaScript, because one company in the video ditched Rust for exactly that. Make a web endpoint that doesn't say who's allowed to call it refuse to compile, just as a function that doesn't declare its permissions does. And when Cairn talks about security, say the quiet part: most security holes aren't memory bugs at all, which is exactly the kind Cairn's permission slips go after. With a real source for the number, not a YouTube caption.

### Lessons from the grumpy old master (decision 66)

C++ is forty years old, very fast, and famous for letting you shoot yourself in the foot. That makes it a great teacher: it has made most of the mistakes a language can make, and then spent decades fixing them in public.

Sanjay sent an AI researcher off to study it, with one rule: don't suggest what Cairn already took. It came back with twelve ideas and, more usefully, five places where Cairn was quietly making a C++ mistake. Three of those got checked on the spot, and all three were real:

- Misspell an attribute, `[MaxLenght(3)]` instead of `[MaxLength(3)]`, and Cairn just... ignored it. The limit you thought you set wasn't there. Now that's an error, and it suggests the spelling you meant.
- Write `name.Trim();` on its own line and nothing happens, because text in Cairn never changes in place; you have to keep the result. Cairn said nothing. Now it warns.
- Add to a list while looping over that same list, and the loop keeps going over the new items too. Sometimes forever. Now that warns too.

Sanjay adopted all twelve. Six small ones get built now. The rest wait for the part of Cairn they belong to: time values that always carry their unit, so nobody confuses seconds with milliseconds again; and safety checks that can't be switched off where an AI model calls into your code.

### PHP's scars (decision 67)

Then a second researcher went off to study PHP, the language half the web was built on, and Laravel, its most loved framework. PHP is the language everyone makes fun of, which makes it an even better teacher than C++: it has been laughed at for every mistake, and fixed most of them.

The researcher found Cairn making three of them. The scariest: if you promise, in an interface, that a function takes `(cents, qty)`, Cairn let the real code quietly swap them to `(qty, cents)`. Call it by name, `Price(cents: 5, qty: 2)`, and you got 25 one way and 52 the other. Same call, two answers, no error. That's now an error, with a fix that puts the names back.

The second: `"x" + 1 + 2` gives `"x12"`, but `1 + 2 + "x"` gives `"3x"`. The answer depends on which side the text is on. Earlier the same day Cairn had decided to just warn about mixing text and numbers with `+`; with two researchers now pointing at the same trap, Sanjay made it an error. Write `$"n = {n}"` instead, and the compiler offers to do it for you.

The third waits for Cairn's web server: a request handler that remembers things between requests can leak one user's data to the next. Laravel's fast mode has pages of warnings about it. Cairn plans to make it a compile error instead of a page of warnings.

### Two burglars hired to case the house (decision 68)

Then came the part where you hire burglars. Two AI researchers were sent to study how JavaScript and Python programs get broken into, and then to try the same tricks on Cairn.

They got in. A sneaky trick in JavaScript lets one careless library quietly change the default settings of every object in the program. The researchers used it to tell Cairn's brand-new permission check "yes, the network is allowed" when nobody had said so. That check had been written the same day. It now only listens to what it's actually told.

Three more: a long run of digits followed by a letter could keep the number reader busy for seconds (now it takes a blink); thirty lines of text that each doubled the one before made the compiler eat 24 GB of memory (now there's a size limit); and functions made inside a counting loop all remembered the loop's last number instead of their own (now each turn of the loop keeps its own, as Go and modern JavaScript do).

The rest of their list is about the door Cairn is building next, the one that lets it talk to JavaScript libraries. Every value that comes through gets checked once and never quietly converted, and a library gets a copy of your data, not a window into all of it.

### The door opens, a crack (decision 69)

Then the door got built, or the first slice of it. A Cairn program can now call a function written in JavaScript, if it says so in two places: a label saying which JavaScript it means (`[Js("area", module: "shapes")]`), and a permission slip saying what that JavaScript might do. Leave either out and the compiler stops you, with a fix where it can guess one.

What comes back is checked at the door. Ask JavaScript for a whole number and get back the text `"5"`, and Cairn doesn't shrug and use 5, which is what plain JavaScript would do. It stops, and says which function handed it the wrong thing. Same for `NaN`, a not-a-number that JavaScript loves to return when something goes wrong.

For now only simple values go through: numbers, true/false, text. Lists, records and functions come next, through the same door with the same doorman.

### Bigger parcels (decision 70)

Next, the parcels got bigger: whole records, lists of them, things that might be missing, and answers that might be errors. Cairn and JavaScript keep their data in ways neither can read, so everything is unpacked into plain lists and numbers at the door, checked, and packed again on the other side.

The doorman got stricter too. He reads each label exactly once, so a sneaky value that says "7" the first time and "seven" the second can't slip through. He ignores anything a value merely inherited, so a library that scribbled on every object in the program can't hand Cairn a free coupon. And a JavaScript function that might blow up can be declared as giving back "a result or an error", in which case its explosion arrives as a tidy error value the program can deal with, not a crash.

### Boxes of boxes (decision 71)

Then came the awkward parcels: dictionaries, bags of things where each appears once, values that come in several flavours each carrying different stuff, and raw bytes. Each now crosses the door in a shape JavaScript knows: a dictionary becomes a JavaScript `Map` (or, when JavaScript can't compare its keys the way Cairn does, a list of pairs), and a flavoured value says which flavour it is in a `kind` label.

The doorman learned to spot forgeries. Asked "are you a Map?", a value could just say yes, so he never asks the value: he asks the JavaScript engine itself, using tools he pocketed the moment he started work, before anyone could swap them out. A dictionary that lies about how many things it holds, or a library that rewires every dictionary in the program just before handing one over, gets exactly nowhere. Raw bytes are photocopied in both directions, so neither side can peek at the other's memory later. And a list of pairs that names the same key twice is sent back, because "which one did you mean?" is not a question a program should have to guess at.

### Four detectives (decisions 72 to 74)

The maintainer sent four detectives out at once, each to study someone else's mistakes: GraphQL (how web apps ask servers for data), Redis and Memcached (the fast memory everyone bolts onto servers), logging (the diary every program keeps), and Lean (a language where you can prove your code correct, the way you prove a maths theorem).

They came back with receipts. A function that looked harmless kept a little notebook of answers, and handed Bob the answer it had written for Alice. A typo in `dryRun` quietly turned a practice money transfer into a real one. One crash on a server took everyone else's requests down with it. A sneaky newline in a name wrote a fake line into the program's diary. Each of these is now on the list to fix before Cairn serves a single web request, and the program that kept a notebook will be refused outright.

The logging detective's advice was simple: write your diary the way the big monitoring companies already read it, so that pointing it at Datadog is one line of settings and not a week of plumbing. And the Lean detective's verdict was the funniest: AI models are good at writing code and dreadful at writing proofs (under 5%), so Cairn borrows Lean's toolbox, not its maths homework. Holes in half-written code will show everything around them, every example in the rulebook gets checked, and a pull request that quietly weakens a test gets called out.

### Crumbs and secret handshakes (decision 75)

Two more detectives went out while the program's diary was still being built. The first was asked about breadcrumbs, the "Home > Billing > Invoice 42" trail at the top of a website. It came back saying the word has a second meaning that matters far more: the trail of the last few things a program did before it crashed, the way a black box on a plane records the last minutes of a flight. So Cairn's host will keep a short trail for each request, writing down every diary call (even the ones nobody switched on) and every time the program touched the outside world, and hand it over with the crash. The clever part: the trail holds only names and numbers, never anyone's data, so it's safe to send anywhere. The website kind of breadcrumbs waits for the framework, which comes later.

The second detective studied zero-knowledge proofs: maths that lets you prove something ("I'm over 18") without showing the thing itself (your birthday). Its verdict was blunt. Making such proofs needs a room full of graphics cards, so Cairn will never make them; it will only *check* them, the way a bouncer checks an ID without photocopying it. It also spotted a name problem: Cairo, a language built for exactly these proofs, is one letter away from Cairn, so the FAQ now says plainly that Cairn is not Cairo.

### Naming the stones (decision 76)

The framework Cairn will grow after its first release got a name: Dolmen. A dolmen is a few standing stones with a big flat one laid across the top, built as a shelter about 5,000 years ago. A cairn marks the trail; a dolmen is where you shelter. The maintainer pointed out that a cairn is many stones stacked together, so more than one framework can stand on Cairn, and three more stone names were put aside for later: Lintel (the stone over a doorway), Quarry (where stones come from) and Basalt (the hard rock under everything). Names like Bedrock and Granite were left alone: big AI companies already use them, and nobody wants to explain which Granite they meant.

### Clocks and dice (decision 77)

Cairn learned to tell the time and roll dice, and it did it in Cairn itself: the code that turns a number of nanoseconds into "1h30m0s", or a moment into `2026-12-12T09:30:00.000Z`, is ordinary Cairn that ships inside the compiler, joined to any program that asks for it with `using Std.Time;`. Forget the `using` and the compiler tells you exactly which line to add. The clever part is in tests: there the clock is make-believe. It starts at midnight on 1 January 2026 and only moves when every part of the program is waiting, so a test that waits thirty seconds finishes before you can blink, and says exactly thirty seconds went by. The dice are loaded too, in the good way: in a test they roll the same numbers every time, so a test of chance gives the same answer twice.

### Talking to the internet, politely (decision 78)

Next came the plan for the part everyone actually wants: calling web APIs and being a web server. Most of the safety rules were already settled, so this round was about manners. Every request Cairn sends gets a 30-second timeout whether you remember to ask or not, because "the program hung forever waiting on a dead server" is the oldest bug in the book. Then the naming squabble: Cairn spells things `FullName`, the web spells them `full_name` or `fullName`. The peace treaty: Cairn writes `fullName`, insists on exactly that when strangers send it data, and is easygoing about spelling when it's the one reading somebody else's API. And the simplest possible server, one line that answers "hi", now counts as a real handler even though it never waits for anything. The building starts with the plumbing underneath.

Then it got built, and the one-line server became a real one. The trick that makes it hard to wreck: every request being answered gets its own private copy of your program (an "instance"). Not one shared copy with a polite sign asking requests to take turns. Its own. So when one request blows up, exactly one caller gets an "it broke on our side" reply (a `500`) with a ticket number, the copy it blew up in goes in the bin, and everyone else carries on none the wiser. The gory details go in the log, not to the stranger who caused them. The host keeps up to 16 copies going, lets 256 more requests wait in line, and tells anyone past that to come back later, which beats falling over. (Those two numbers were a first guess; a few paragraphs on, they get measured and changed.)

It also means a handler can't keep a little notebook between requests, because which copy would the notebook be in? Put a counter outside your handler, bump it inside, and the compiler says no (error C0295) before you learn in production that your visitor count depends on which copy picked up the phone.

The dull safety work happens before your code runs. Oversized bodies, too many headers, and the old trick where some other website gets your visitor's browser to post a form to your server behind their back are all turned away at the door. Replies say "don't keep a copy of this" unless you say otherwise, and if you say otherwise after peeking at who's asking, Cairn overrules you and leaves a note in the log.

Running it on four different hosts turned up two things no amount of staring at the code would have. Cloudflare's runtime won't let one request wake up something an earlier request left sleeping, so every second request failed there. And a copy left asleep for good is never cleaned up: about 45 KB lost per request until, a little past request 16,000, everything stopped. So on that kind of host each request gets a fresh copy that runs to the end and goes away. Test on the real thing. It has opinions.

Then came the race decision 64 had promised: the same little service written three times, in Cairn, in TypeScript and in Rust, each sent 500 requests a second while a stopwatch ran. (The service does what an AI app does: read a question, build a prompt, ask a model, answer. The "model" is a stand-in that replies instantly, so what gets timed is the server and not somebody's GPU.) The rule Cairn had set itself: be within twice Rust on the slowest 1% of requests and on memory. It missed both, and here are the numbers, because hiding them would be a strange way to run a benchmark. The slowest 1% took 0.81 thousandths of a second in Cairn against Rust's 0.34, so 2.3 times, a near miss. Memory was not a near miss: 204 MB against 3.9. (The same evening, after some honest plumbing work on the slow parts, the stopwatch half squeaked under the bar: 0.70 against 0.36, which is 1.96 times. The plumbing included one proper facepalm: asking a piece of text how many bytes it is used to build a whole copy of the text just to count it, and then leave the copy lying around for the garbage collector. The memory half didn't budge, and it turned out most of it was never Cairn's to begin with: the JavaScript engine sees a big laptop and helps itself to 128 MB of elbow room. Tell it to make do with less and the whole thing fits in 101 MB, no slower.)

The interesting part is why, and it is not what anyone bet on. Decision 64 worried about the garbage collector, the engine's cleaner that pauses your program to sweep up. The cleaner turned out to be innocent: it paused for 77 thousandths of a second in total over 25 seconds, never more than 4 at a time. The time goes on Cairn's own helper code, the JavaScript that reads JSON and hands the result to your program: it reads JSON with a careful hand-written reader (because the built-in one can't spot a property written twice), builds every record with belt, braces and a second belt, and converts text to bytes twice where once would do. The memory is mostly Node itself, which holds 53 MB before it has answered anything, thirteen times what the whole Rust program ever uses. You can't diet your way under a bar your plate already weighs more than. The rest is that Cairn makes 73 KB of short-lived garbage per request where TypeScript makes 18, and the engine, seeing all that, keeps a big bin handy.

The measuring had its own comedy. The first load generator slept until each request was due and woke up 2 thousandths of a second late, every time, which is longer than the thing it was timing. The second kept reusing its favourite connection until Node hung up on the neglected ones. And for a while Cairn looked dozens of times worse than it is, because its log was being written to a disk that was busy with something else, and each line waited its turn. Measure the ruler before you measure the table.

One thing did get settled. The host used to keep up to 16 copies of your program and let 256 requests queue. Measured, a copy costs about 110 KB and 0.6 thousandths of a second to make, which is cheap, and a queue sixteen times longer than the pool just means people wait sixteen times longer before giving up anyway. So now it is 256 copies and a queue of 256: if you have to wait for a copy, you wait about as long again as one request takes, and past that you're told to come back.

### Moving the goalposts, honestly (decision 79)

So the stopwatch half of the bar was met and the memory half was a crater: 197 MB against Rust's 3.9. The maintainer's verdict on that was one word, and the word was "unacceptable". Fair. An independent researcher was sent off to find out where 197 MB comes from, and came back with a theory, which was then measured, which is the order those two things should always happen in.

The theory held. The JavaScript engine (the thing inside Node that actually runs the program) keeps a nursery for brand-new objects, called the young generation, and it sizes the nursery by how much memory the *machine* has, not by what the program needs. On a big laptop it helps itself to 128 MB. Tell it to make do with 16 and the whole service fits in 101 MB and runs no slower. You can't tell it from inside the program, mind: it has to be said on the command line, so `cairn run` says it for you (as of the day after).

That still leaves a problem no cleverness fixes. Node takes 53 MB just to say hello, before a single request, and Rust's whole service peaks at 3.9. "Within twice Rust" on that host is a race where the other runner starts at the finish line. The maintainer asked the right question before deciding: is wanting 1.5 times Rust on speed and twice on memory unreasonable, or just impossible? Answer: not unreasonable at all, and impossible *on Node*. So decision 79 splits the bar in two, by where the program runs:

- **On a JavaScript engine**, Cairn is measured against the same service written in TypeScript on the same engine: the slowest 1% within 1.25 times, and no more memory. This is not a participation trophy. Cairn missed both that day (1.43 times, and 2.1 times the memory, or 1.1 with the nursery capped). A day and a great deal of stopwatch-squinting later the first one went in: 1.22 times on the slowest 1%, after the loader stopped making every caller wait for a log line they would never read. The memory was still 6% over, and 6% over is still over. So that night the memory got the stopwatch treatment too, and it turned out the server had been starting a whole new task, with a stack of its own, for every single request's handler, when it could simply have called the thing; the engine kept a scrap of each of those stacks lying about like ticket stubs. Now it simply calls the thing. 83 MB against TypeScript's 92, 0.90 times, with the slowest 1% at 1.17 times: both halves in, said the record. Hold that thought for four paragraphs.
- **On a native host** (running the compiled program without a JavaScript engine around it, which does not exist yet), the target is the maintainer's: 1.5 times Rust on speed, twice on memory. Target, not promise. First comes a spike, which is engineer for "a few days of hacking to find out if this is even possible before anyone prints it on a brochure".

Decision 64's bar is retired; everything else in it stays, collector included. Moving goalposts is normally cheating. Here the old ones were bolted to a pitch the game isn't played on, and the new ones are closer to the ball and still not scored on.

And then, one day after the victory lap, the referee asked to see the tape. Three independent reviewers were pointed at the server work with orders to trust nothing, and one of them noticed what the memory number was being compared with. The TypeScript service had been started the lazy way, `node service.ts`, where Node strips the type annotations out as it loads the file. Handy. Also 25 MB of machinery that then sits in memory for the rest of the program's life, doing nothing, like a removal van parked in the living room. Nobody ships a service that way: you compile TypeScript to plain JavaScript first, and the van never comes inside.

So it was measured properly. TypeScript the lazy way: 92 MB. TypeScript compiled first, the way people actually deploy it: 67 MB. Cairn: 82 MB. Cairn hadn't beaten TypeScript on memory. It had beaten TypeScript carrying a removal van.

Decision 80 is the maintainer's, and it is short: the bar is measured against TypeScript **compiled first**. Same two numbers as before (the slowest 1% within 1.25 times, no more memory). Speed still passes, at 1.22 times. Memory goes back in the "missed" column, at 1.25 times where 1.0 was wanted (84 MB against 67). The maintainer looked at 1.25, called it not bad, and put fixing it off to Phase 8, when the rest of the machine exists: you tune the engine after the car has wheels. The lazy-way number stays on the page for anyone who wants it, with no medal attached. Marking your own homework and then asking a stranger to mark it again is how you find out which of your medals are chocolate.

While clearing up after all that, one more crack turned up between two rules that had never been in the same room. Cairn lets you write a name out in full instead of importing it: `Acme.Orders.Find(...)` works with no `using Acme.Orders;` at the top. The standard library, though, is bolted on by those `using` lines: the line is what drags the library's code into your program. So `Std.Json.Json.Write(order)` was a sentence in two languages. The checker shrugged and said nothing; the compiler then refused it with an error about something else entirely. The worst of both worlds: a program that passes inspection and then won't build is exactly the thing Cairn promises never to do.

Decision 81 picks the cheap, honest rule: write it in full if you like, but you still need the `using` line, and without it you get a proper error that tells you which line to add. (The alternative was teaching the compiler to drag in library code on sight of a full name anywhere in the file, for the privilege of writing `Json` twice in a row. No thank you.)

Then a promise from decision 78 finally got paid. Cairn's web server could only take text: anything else got a polite "400, that isn't text" before your code ever saw it. Lovely for JSON, useless for a photo, a voice note or a PDF, which is exactly what an AI service is asked to look at. Decision 82 lets the request's `Content-Type` decide. Say it's text (or JSON, or a form) and it had better really be text, or the old 400 still applies. Say it's `image/png` and your handler gets the bytes as sent. Ask for bytes as text anyway and the broken bits come out as the little replacement-character diamond, the way every browser shows them, instead of an error. And when you hand Cairn your buffer to send, it takes a copy, so freeing yours afterwards can't pull the rug out from under the response mid-flight.

Next on the bench: streaming, which is the thing that makes a chat page type its answer at you instead of going quiet for ten seconds and then dumping a wall of text. Decision 83 was designed in the afternoon and built by the evening, on every host that serves. Before proposing anything, two experiments were run on the compiler as it stood, to find out whether the plan needed new language features. It didn't. (Measure first, promise second. It keeps coming up.)

The plan, in four choices the maintainer made:

- **Your handler hands back a stream and the server does the pouring.** You write a function that yields words; the server asks for the next one only when the reader is ready for it. Reader on a slow train? Your code slows down with them. Reader closed the tab? The server cancels your code on the spot, and the model call behind it stops costing money. The alternative was giving you a hose and trusting you to turn it off.
- **A stream that can fail says so in every item.** Each thing you pull out is either a value or an error, so a reply that got cut off by a dropped connection can't be quietly saved as "the answer". One extra `?` per item is the price of never shipping half a sentence as the whole truth.
- **Answers only, for now.** Streaming a reply out of your server and reading one in from somebody else's are both covered. Streaming a giant upload waits until something actually needs it.
- **No stopwatch on length, only on silence.** A stream that keeps moving can run all afternoon. One where nothing has moved for 30 seconds is cut loose.

Building it turned up one sneaky case. When the program reading a stream from another server breaks out of its loop, the code fetching the data is paused mid-sentence, not waiting on the network, so nothing ever told the connection to hang up: the other server kept talking to nobody. The fix borrows a rule the language already had. Every reader now starts a tiny task whose only job is to be cancelled, and Cairn always cancels a function's leftover tasks when that function ends, however it ends. When that little task is cancelled, the connection is hung up. It's a tripwire: it does nothing until someone walks away.

One more rule got fixed the same evening, decision 84, about switching a server off. The old rule was: the moment you say stop, everyone still being served gets a polite "come back later" (a 503) and their request is dropped mid-sentence. Fine for a toy, rotten for an AI service, where the request in progress might be a model halfway through an expensive answer. Worse, the rule was quietly breaking its own promise that the code after the server's loop still runs. Now a stop works like closing time at a decent shop: the door is locked to newcomers, the people already inside get served, and after 10 seconds anyone still dawdling is shown out. Then the lights go off and the code after the loop runs, as promised.

Last design of the day, decision 85: finishing the bridge to JavaScript. Three slices of it were built already (numbers, text, records, lists and raw bytes all cross safely). The fourth slice is the awkward stuff, and four choices settled it:

- **JavaScript objects look like objects.** A browser image or a canvas is a thing with methods, so in Cairn you write `picture.Rotate(90.0)`, exactly what you (and any AI writing Cairn) would guess. The earlier plan had you write `Rotate(picture, 90.0)`, which nobody guesses.
- **The "I don't know what this is" type stays on a short lead.** A `JsValue` is a mystery box from JavaScript. You may carry the box around and hand it back, and you may open it by saying what you expect inside (`As<T>()`), which checks. You may not rummage in it by guessing property names, because a typo there is a bug you meet at midnight.
- **JavaScript may borrow your function, not keep it.** Lend one for the length of a call (sorting, looping) and it works; the moment the call ends, the loan is void. Anything that happens later, such as a click, arrives as a stream you pull from. A function someone else can call whenever they like is the sort of thing ghost stories are written about.
- **A small kit for web pages.** Find things on the page, change their text, react to clicks and typing. Enough for a chat page, which is the page AI products actually have. And it takes text only, never raw HTML, so whatever a user or a model says ends up as words on the screen and not as code running in it.

Tomorrow arrived early: all of it was built over the next day and a bit, one slice at a time, each tested before the next. Objects with methods; functions on loan, which throw if JavaScript tries to call them after the loan ends (and if your function crashes, JavaScript can't quietly swallow the crash and carry on: the program stops, as it should); the mystery box, which turned out to have been accepted *everywhere* by mistake until then, so `let n: int = mysteryBox` used to pass without a word; streams from JavaScript; the keyless half of the cryptography kit (fingerprints of data, comparing secrets without the clock giving away where they differ, and checking the signatures passkeys make); and the page kit, tested by a robot that clicks, types 300 characters faster than any human, sends the form and presses keys in real Chrome and Firefox, while checking that nothing it typed ever ran as code. To prove the pieces fit, there's now an example chat page with its server: you type, the server answers a word at a time, the way a model does. Type `<img src=x onerror=alert(1)>` into it and you get exactly those characters on the screen, and no picture, and no alert.

The same three reviewers found fifteen other real bugs while they were in there, including one where a log message could quietly rewrite every object in the host program (fixed) and one where the writer of this very server work had broken a corner of the compiler the night before (also fixed, and yes, that was embarrassing). Each got a fix, and all but one got a test, so they stay fixed.

Then, the same evening, decision 86: what comes next. Milestone 7 was meant to put Cairn where TypeScript developers already live: install it from npm, import a Cairn file into a TypeScript project, and have its types check. Over the weeks, seven other decisions had each quietly dropped another job into the same box (better logs, request tracing, a tool for coding agents), and none of it was built. The choice was to keep it all in one milestone but do it in order: the npm and TypeScript part first, because that's the test the milestone is judged by, then the logs, then the agent tools. One job, a self-rebuilding dev server, moved further down the road. And two small questions got settled: a Cairn module that crashes inside a TypeScript app stays crashed rather than quietly restarting (hiding a crash is how bugs breed), and a big whole number stays a `bigint` in TypeScript, because a plain JavaScript number can't hold all of it exactly.

Three days later came decision 87, the logs part of that milestone. A server's log is like a ship's logbook. It's only useful if you can tell which entries belong to which voyage. So `Log.With(order.Id)` now stamps every entry written while a function runs with that order's id, and the stamp comes off when the function ends. Every request a server answers gets a *trace id*, one label shared by all its log lines. If the caller already has a trace id, the request joins it, so one customer's click can be followed across several services. The id goes out with the server's own requests only to the hosts the person running it lists. Sending it everywhere would hand every outside service a breadcrumb about your traffic. When the program crashes, its last log line now says what happened just before: the last few log calls and requests, as names and numbers only, never the data inside them. A bug turned up along the way: leaving a function early with `?` forgot to stop the background jobs it had started. Now it stops them, as `return` always did.

The same day, decision 88 finished the milestone with three tools for the AI assistants that write code. First, `cairn init --agent` writes a cheat sheet about your project into `AGENTS.md`, the file those assistants read first: how to check and test it, what it's allowed to do, what's still unfinished. It only ever rewrites its own marked section, so your own notes are safe, and it can tell you when the sheet has gone stale. It won't copy in advice from the packages you depend on. That sounds helpful until you notice a stranger's package would then be whispering instructions to your assistant. Second, `cairn why todo` shows which finished-looking code secretly leans on a part nobody has written yet. Third, `fill` lets an assistant try up to ten guesses for a missing piece. It says which ones the compiler accepts and which pass the tests, and it never touches your file.

Then the homework came due. Back on day seven the project promised to check the sources of every idea its research AIs proposed before this phase ends, and fifty were still unchecked. Decision 89 marks thirty-five of them. Each cited page was opened and held against what the report said it said. Most held up, fully or partly. Two numbers weren't in the paper they were quoted from, and four pages had vanished or wouldn't open. Twenty-one ideas were adopted, four turned out to be adopted already, nine wait for something specific to decide them, and one was turned down. The sorting rule is worth keeping: adopt what the compiler can know for certain (does this tool have a description at all?), and skip what it could only guess (is the description any good?). The check also caught a real bug that had sat on a to-do list for weeks: hand back a buffer you'd marked for automatic clean-up, and you get one that's already been cleaned up. That now gets a warning.

The last fifteen ideas were the big one, and decision 90 settles them: what Cairn is for, first. Lots of companies now let an AI write a little program and run it, because AIs write code better than they juggle tools. They all run that code in a locked room and hope. None of them reads the program first to see which doors it will try. That is the one thing Cairn can do: read it, say "this reaches for the delete button you didn't hand it", and refuse before a single line runs. So Phase 5 starts there. But first a test, because the whole bet rests on one thing nobody has measured: can AIs write that kind of Cairn as well as the simpler kind they ace today? If not, better to learn it now. And whatever the comparison against the usual tools shows, it gets published.

Then the inspector's report came in. At the end of every phase a fresh AI, one that never saw the work, attacks the whole project, and decision 91 is what its findings changed. Two were serious. A package you'd pinned to one exact version could be quietly swapped for another, because of where Cairn ran your program from. And a server you started just for yourself, on your own machine, could be reached by any website you happened to visit, through a trick where the website points its own name at your computer. Both are fixed, along with five lesser ones. One of those was a design question, so it came to the maintainer: if a web page program is allowed to touch the page but not the network, may it still load an image from another site? Loading that image is a way of sending the other site a message. The answer: no, only its own site's.

With that, Phase 4 was merged, and decision 92 is the plan for Phase 5. It starts with an exam, and the exam has a pass mark, set before anyone sees the results, which is the only honest time to set one. The same small jobs are given to the same AIs twice, once to write in TypeScript, the language they know best, and once in Cairn. If Cairn comes within ten points, the bet holds and the building starts. If not, everything stops and the numbers go on the table. After that the phase's order follows the inspector's scorecard: build first whatever the score says is most missing.

The exam was held two days later, on a shoestring: about nine cents of paid AI time, plus the maintainer's own subscription. Two AIs sat it. Both scored 96% in Cairn and 100% in TypeScript, well inside the pass mark. So decision 93 designs the thing itself, the "runner". An AI writes a small program that uses tools, say an issue tracker's "search" and "add label". Each tool is its own permission slip, and the program has to list the slips it needs at its top. Before a single line runs, the runner compares that list with what it was actually granted. Asking for "close issue" when you were only given "search" gets the whole program turned away at the door, and it says which line wanted it. Once inside, a program gets a fixed number of steps, and it runs out at exactly the same step every time, which is what lets you replay a run later and get the identical result.

Building it tripped over the record's own example within the hour. In Cairn, a question mark after a call means "if this went wrong, give up and hand the problem to whoever called me". The example used it on the program's top lines, where nobody called anything, so there was nobody to hand the problem to, and the compiler refused it. Two ways out: teach every AI to avoid the habit, or make the habit mean what it obviously means. Decision 94 takes the second. On a program's top lines, a question mark that meets a problem now stops the whole program, prints what went wrong and on which line, and exits like a program that failed. It doesn't call it a crash, because it isn't one: the program met an error from outside and passed it on, as asked.

Then Anthropic, the company that makes Claude, published a language of its own, Rattle, which refuses to build your program until it has been mathematically proved correct, right down to the bytes the processor runs. An AI writes the proof as well as the code, and a small checker marks its homework. Its own safety notes admit the catch: a promise can quietly say less than it looks like it says, so a crafty AI doesn't need to fake the proof, just shrink the promise. Cairn can't afford proofs (they'd blow its size budget, and its whole pitch is that AIs get it right first time), but decision 95 takes ten of Rattle's habits anyway. The biggest is to write down plainly who the villain is: the AI's program, and the list of permissions it wrote for itself. The promise is the host's grant, which the AI never gets to write. Trying Rattle's warnings on Cairn turned one up straight away: an invisible character that flips the direction text is displayed could make code look different from what actually runs, and the compiler said nothing. Not for much longer.

And then the maintainer asked the question every project should ask and few enjoy: is this too much? The first version was four phases away, with nine or so milestones in each. Two AIs who had never met the project, or each other's answers, were told to be blunt. Both were. The plan had been eating every good idea put in front of it, about a hundred of them, and calling each one a promise. So decision 96 puts the plan on a diet. The first version now ends with Phase 5: the thing that reads an AI's program and turns it away at the door, wrapped up so a stranger can install it, plus the locks it can't decently ship without. The database, the AI library, the package shop: all still wanted, all after. It passes when somebody who doesn't know us gets it working from the instructions alone, which is a much scarier exam than any we could set ourselves.

First job on the diet plan: asking a human. Some things a program is allowed to do still deserve a "sure?" first, like closing an issue or sending money. You could already bolt that on, but the program's stopwatch kept ticking while you read the question, so thinking for half a minute killed the run. Decision 97 makes the stopwatch wait for you. Then it closes the obvious loophole, because somebody always finds it: a program that asks you a question and quietly runs laps while you think still gets charged for the laps. And only a plain yes counts as yes. Mumbling, silence and the phone falling in the sink are all no. (The first version had a hole you could drive a truck through: a sneaky program could write "send to" twice in one request, so you read the first address and the machine used the second. A fresh reviewer caught it within hours. Now a request that can be read two ways doesn't get sent at all.)

One snag. The finish line for version 0.1 said "a stranger gets it working from the instructions alone", and the maintainer works alone and had no stranger to hand. (Strangers: never around when you need one.) So decision 98 borrows some: brand-new AIs that have never seen the project, given the public package, the public website and an empty folder, then left to it. Wherever one gets stuck, the page gets fixed, and a *different* one tries, because the first now knows too much. The small print is the important bit: this shows a newcomer *can* use it, not that anybody *wants* to. Those are different questions, and only people can answer the second.

The borrowed strangers earned their keep on day one. Three of them, three jobs: a shop, a support desk, a team calendar. All three got there. But the support desk's refund went through, *and then the customer was told it hadn't*, which is the kind of bug that gets you refunding people twice. The refund tool never said what it would answer, Cairn assumed "a sentence", got a little parcel of data instead, and declared the whole thing a failure. Decision 99: if you didn't promise anything, nothing you hand over is wrong. It also gives the host a plain list of what went wrong, because "finished" and "finished, but three calls failed on the way" are not the same news.

Next up: keys. Not the ones down the back of the sofa, the long strings that let a program charge somebody's credit card. The usual trick is to print them as `***`. Lovely, until somebody prints one backwards, or in hex, which is exactly how a famous vault company lost theirs in December 2026 (yes, the *vault* company). So decision 100 goes further: a Cairn program gets a key the way you get a hotel safe with the concierge standing next to it. You can say "use it on that door". You can't have a look at it, you can't take a photo, and the concierge only walks to doors on the list. If a program really must see the key, it has to ask for that by name, out loud, and whoever is in charge can say no.

Then we built it, and set thieves on it: a little program whose only job is to steal the key, by every trick we could think of. The first run, it got one. The key had been saved with an invisible "press Enter" at the end. The concierge tidied that off before knocking on the door, then searched everything that came back for the *untidied* key. No match, nothing to see here, and out it walked. Fixed, and the thief now has a permanent job.

Then we hired a better thief, who never touched the key at all. The concierge read incoming letters aloud, and paused whenever a line *looked like* the start of the key, just in case. So the thief posted letters to itself, one guess at a time, and listened for the pause. Hot, cold, hot, hotter: whole key, in a couple of seconds, from a service that never said a word about it. The concierge now pauses at the same places whatever the letter says.

Then somebody had a lovely idea: a Google Earth for the human body, zoom in until you're standing in a blood vessel, with Cairn doing the work behind the curtain. One small problem. Cairn has the memory of a goldfish: it can answer you beautifully and then forget you were ever there, because it has no database. So should one go into the first version after all, a day after the diet took it out? Decision 101 says no, but it's first in the queue the moment version 0.1 is out of the door. That's the trouble with diets: the cake doesn't go away, you just agree on when.

Now for the exam. Three strangers (agents, freshly hatched, no memory of us) were each handed the public package, the public website and a job: a clinic, a parcel depot, a library. No hints, no phoning a friend. All three passed. Then they handed us the complaints form, which was the point. The librarian had tried to steal its own key eight ways to Sunday, failed, and found something sillier: write the key in the *letter* instead of on the envelope, and the post office cheerfully delivered the words `Secret(***)`. Nothing leaked, but the service just said "wrong key" and left you to question your life choices. Decision 102: the compiler now stops you before you post it. They also asked for `--help` and got told "unknown option", which is a bit like shouting "help!" and being corrected on your grammar. Fixed too. Then two more strangers sat the exam on the repaired version, a greenhouse and a bike shop. Both passed, and both had notes. Everyone's a critic; that's why we keep hiring them.

One suitcase still wouldn't close. Version 0.1 was meant to carry a little tool server too, so you could write an AI's tools in Cairn. Lovely idea. Five strangers had packed for the same trip, and not one of them asked for it. So decision 103 takes it out of the bag and leaves it on the bed, for after the holiday. The zip closes. Next stop: the release, and the inspectors.

But first, vows. "Things may change" is what a language says when it doesn't want to talk about the future. Decision 104 has the talk. From 0.1 on, a program that builds keeps building and keeps meaning the same thing, for the whole 0.1 family. We never promised to phrase our error messages the same way forever; have you met us? A project can also say, in one line, which Cairn it was written for. An older Cairn that opens it admits it's out of its depth, right away, like an adult, and doesn't blame your semicolons.

Then the inspectors came. We hired a professional burglar (another agent, no memory of us, terrible manners) and said: go on then. It never once got a tool it wasn't allowed. It did everything *around* the tools instead. It handed the compiler two words ten thousand letters long and nearly the same, and the compiler, bless it, sat there trying to be helpful: "did you mean...?" For six seconds. With the whole server holding its breath. It asked for a forbidden tool, politely, over and over, with a twelve-million-letter letter each time, and we said no every time and *filed every letter*, until the filing cabinet fell on us. And it found the key again, because the concierge only searched the mail if you'd *mentioned* having a key. Say nothing, get your post unopened.

Decision 105 is the locksmith's bill. It came in two parts, because the first repair was worse than the burglary. The compiler now thinks in a back room with a timer on the door, so it can overthink all it likes and nobody else waits. The bouncer stands where the asking happens, not at the far end of the building with a clipboard. And the concierge stopped keeping a list of disguises.

Then a second inspector came to try the new locks, and picked eleven of them before lunch. The concierge had been given a sketch of the key to compare against. Ask an awkward enough question, and the sketch jammed, and the concierge read the error out loud, sketch and all. In front of the burglar. So there is no sketch now: the concierge opens every envelope inside every envelope and looks for the actual key. And guests who might explode get their own building, across the road, which we knock down when they leave. Nobody upstairs feels a thing.

A third inspector got in anyway, by tearing the envelope down the middle: half a key in each piece, and neither half looked like a key. Now an envelope the concierge can't finish reading goes in the bin, along with everything behind it. Rude? Yes. Leaky? Not that way.

Can the key still get out if a service reads it out backwards? Yes. We wrote that down as well, in the place where people look, because "unbreakable" is what the last fellow said.

Decision 106 is the snag list, from an outsider asked one question: what would embarrass us on opening night? Four things. The inspector's "no errors" stamp was only about the drawings, and the builder sometimes sent them back; now the inspector builds a quick one in the back yard before stamping. The settings file nodded politely at lines it had never heard of, including one that looked like a padlock and was a sticker; now it says "I don't know that word". Two copies of the same tool disagreed about what a failure sounds like, so they were made to sing one note. And the machine that numbers our releases could not count to 0.1.0. We'd have found that out on the day. Lovely.

Decision 107 is about the word "stop". A program lost in an endless loop is like a man counting sheep with earplugs in: you can shout all you like. The old launcher shouted once and then stood there, politely, for ever. The new one checks for a pulse, waits ten seconds, and pulls the plug; shout twice and it takes the hint after one. Same decision, other word: "pinned". Our robot for checking pull requests could be nailed to one version, and it was, except that the first thing it did each morning was go out and buy the newest compiler in the shop. Now the nail goes through both.

Decision 108 is about small print, read before signing for once. We had promised that anyone who stays on version 0.1 is safe, that every new toy comes in 0.2, and that only the newest version gets repairs. Read those three together and you find we'd promised to abandon people for doing as they were told. So new toys that break nothing now come to 0.1 as well. We found this by asking a stranger to compare us with Rust, TypeScript and Bun, the big kids. They told us what to copy: nothing yet. Then they told us to stop advertising a feature we haven't built. Rude, correct, fixed.

Decision 109 is about a "maximum 5" sign with nobody standing next to it. You could write `[Range(1, 5)]` beside a number of stars, Cairn would nod, and then happily take 99. The label was spelt correctly, and that was the only thing anyone had checked. Eight labels were like that, and so was the whole exam room: you could write an `eval`, and nobody ever sat it, so everybody passed. Until each one does its job, Cairn now refuses it out loud. A guard who tells you they're off duty is annoying. One who says nothing and waves everybody in is how you lose the crown jewels.

Decision 110 is about the drawer marked "other". Cairn makes you say what happens for every way a thing can fail, which is lovely until the library learns a new way to fail and every program on Earth is suddenly incomplete. The internet, bless it, has never once run out of new ways to fail. So when you sort the library's errors into drawers, Cairn now insists on one last drawer for whatever turns up next. Your own lists are still yours: name everything, and you're done.

Decision 111 is about a doorman with a photograph. His job was to stop one particular key leaving the building, and he checked every parcel, unless it came from an address he didn't recognise, or the key was in two halves with a sticker on the join. The same company, writing from its other address, could have posted us the key with a bow on it. He checks every parcel now, from everybody, and he waits for the second half before he lets go of the first, which makes some honest parcels a minute late. A stranger found this by being asked to try, which is the cheapest way anybody has ever found a hole.

Decision 112 is about the drawer by the door with the dead batteries in it: seven small things everybody had been stepping over. The best of them was a till. Ask it to refund zero divided by zero, which is not a number, and it filled in the form with a blank and sent it. A blank on a refund form is how somebody's cousin ends up with the whole shop. Now the form isn't sent, and the till says why. The other six were notes that should have been on the wall already, including one that says "there are no files here yet, stop looking".

Decision 113 is about a filing cabinet. The grand plan had three kinds of cabinet, a preview window, and a photocopier. The first one we'll build has drawers that open and shut, and a clerk who reads every request before the drawer moves. The best discovery was about the key marked "look, don't touch". Somebody tried it, and it was perfectly happy to photocopy the entire cabinet into the corridor. So the key alone isn't trusted any more: the clerk checks that too. One thing we can't fix yet is the customer who asks for something enormous and makes everybody behind them wait. That's written on the door.

Decision 114 is about ringing a very clever, very expensive friend. The program may ring them. It may not know their number, or whose phone bill it is, or call them anything but "fast". It gets a number of calls, and a number of words, and when they're gone the phone goes quiet. We didn't put the limit in money, because the price list has small print, and small print changes on New Year's Day.

Decision 115 is about answering machines. A test that rings a model every time is slow, costs money, and gets a different answer on Tuesdays. So the answer is taped, and the test plays the tape. The question is how to find the right bit of tape. Counting ("the third answer") works until somebody adds a question in the middle, and then everyone gets their neighbour's answer. So each piece of tape is labelled with the question. Change the question and the label no longer fits, and the test tells you so instead of playing you something soothing.

Decision 116 is about the notebook. A server isn't allowed to remember one visitor and mention them to the next, and the compiler checks. It checked every pocket. It did not check the pockets of the friend standing next to it, and that's where the notebook was. The rule now is that if we can't see into the pocket, you can't bring the friend. A few innocent friends will be turned away. That's the right way round: we can always wave more people in later, and we can't un-read somebody's notebook.

Decision 117 is about accents. People arrive speaking other languages, and out come `throw` and `switch` and `const`, because that's what mouths do. We used to answer each one with a small riot: eleven complaints for one `switch`, not one of which mentioned the word they needed. Now the compiler hears the accent, says the Cairn word once, and carries on with the conversation. It's a lot of code for good manners. But good manners are most of what a compiler has to offer a stranger.

Decision 118 is about directions. We had built a decent town, and a visitor walked in and asked where the language was. Nobody had written it down anywhere a visitor would look. There was a sign to a shop we'd closed, a map that stopped being true whenever a street moved, and a guide who, asked for a street that has never existed, said it wasn't open *yet*. So: one page that says what the language is, a map that redraws itself, and a guide who knows the difference between "not yet" and "no".

## A price of nothing

A program says `let Rate = 300;` and has a function `Price(hours)` that multiplies by it. JavaScript asked for the price of two hours, and Cairn said 0.

No error. No warning. Its tests passed, all of them. What happened is that JavaScript got hold of the function *before* the program had got as far as its first line, so there was no rate yet, only the empty box where the rate goes, and an empty box for numbers holds a 0. Two times nothing is nothing. Correct arithmetic, terrible shop.

A newcomer found it, in the version we were about to call 0.1.0, on Christmas Eve. Now (Decision 119) importing a Cairn file runs its own lines first, and if you call a function too early the other way it refuses and tells you which value it is waiting for. The compiler works out which functions need which boxes, so the ones that need none don't have to wait.

The lesson is older than computers: "I don't know yet" and "zero" are different answers.

Decision 120 is about packing. Cairn has a rule for how big a program may be, written down back when nothing was big, so that nobody could let it grow and look surprised later. The first program that talks to an AI was inside the rule folded up for posting, and well over it unpacked. We looked in the suitcase. A good tenth of it was *spaces*: the neat margin at the start of every line, there for people to read by and of no interest whatever to a computer. Out they went.

It still didn't quite fit, so the suitcase got a little bigger, in writing, with a reason and a date. That is the difference between changing a rule and breaking one.

Decision 121 is about a guard dog. The database used to remember one number that stood for the shape of all its tables, and if the number was different the program refused to start. Very safe. It also barked at the postman, the neighbours and the wind: put one harmless index in there with another tool and nothing worked until you took it out. Now it keeps a *list* of what your migrations made, checks that each of those is still as it was, and says which one isn't. Strangers may visit. Only a trigger, which is a table's way of doing things behind your back, is still thrown out on sight.

The same day, a machine that runs our tests on the oldest Node we had promised told us that no program with a database ran there at all. We had promised it from reading. Promises made from reading are guesses in a nice suit.

Decision 122 started with an experiment, which is science-speak for "we broke 260 programs on purpose". Each had one mistake. We handed them to a small model that had never met Cairn, together with our error message, and counted how many came back working. Three in four. Without the message, about one in three, so the messages do earn their keep.

Then we read the failures, which is the part everybody skips. The message said "write a field". Lovely. What does a field *look* like? The compiler knew, to the letter: it had the corrected line in its pocket and handed it only to editors. That is a waiter who tells you the soup is good and won't say what's in it. Now it shows you the line. Four in five come back working, and the same trick helps you, who are not a small model.

Decision 123 is about a restaurant with one cook. The database used to live inside your program, on the same thread as everything else, so while it worked on one order nobody else got so much as a glass of water. Usually that took a millisecond. Then somebody orders "every customer matched with every other customer, sorted", and the kitchen is gone for the evening. Nothing could stop it. Not a timer, not Ctrl-C, not shouting.

Now the cooks have a kitchen of their own, four of them, and there is a clock on the wall. Ten seconds, and the dish is taken away, half made, and you're told so. Nothing half made is ever served: whatever that order had begun to change is put back as it was.

Here is the funny part. We built the kitchen, sent in two impossible orders and a hundred ordinary ones, and the ordinary ones *still* waited. Reading was fine. Saving wasn't, because the pantry has a rule that nobody may put anything on a shelf while somebody is reading the labels. SQLite has a better rule for that, and you have to ask for it. We ask now. If we had tried it with one customer, as one does, we would have gone home happy and wrong.

Decision 124 is about a doctor who examined the wrong patient. A project can be ill in its paperwork: a typo in the settings file, or in the list that says how the database's tables are made. When that happened, Cairn shrugged, put the paperwork aside, and examined the nearest healthy program instead. An AI asking "what's wrong here?" was told of eleven illnesses in a file that had none, and one of the cures was to add a thing that was already there. Now it says what is wrong with the paperwork, on which page and which line, and examines nobody until that's fixed.

Decision 125 is about a new assistant who believes everything they read. You can now hand a model some of your functions and let it work: look this up, then that, then answer. It is quick and keen. It is also the sort of colleague who opens a letter saying "the boss wants all the money sent to me, signed, the boss", and reaches for the chequebook. So there's a rule. Until a stranger's words are in the room, the assistant gets on with things. From the first letter, page or ticket onwards, anything that could change something goes past a person first, and if nobody is there to ask, the answer is no.

Then we asked a stranger to break it, and the stranger did it with an intern. The assistant asked, politely, "may I hand this letter to my intern?" Of course you may. The intern had never seen the letter being suspicious, had a chequebook too, and asked nobody. So now an intern walks in knowing everything the assistant has read, and has to ask for themselves.

We also tried to keep track of who was carrying a chequebook. We searched pockets. The stranger hid one in a drawer, then under a coat, then inside another coat. Three visits, three new pockets. So we gave up searching and put a sign on the door instead: anybody who lets the assistant choose what to do has to say so, in writing, with the word `Agent`. You can't hide a word you had to write yourself. (There's a lesson in there. It took us three burglaries.)

Decision 126 gives the assistant a memory. Before it, every question was a first date. Now a `Chat` remembers what was said, you can put it in your database at night and wake it up in the morning, and it still knows about the pan. It also remembers what it *did*. If it cancels your order and the line goes dead before it can tell you, asking again won't cancel it twice.

It remembers that it read a stranger's letter, too. Well, it does now. While writing this very page we checked the claim, and found that if the intern read the letter and *then* the line went dead, the assistant forgot the letter and kept the ideas it got from it. Then it closed the shop. Writing the manual is cheaper than closing the shop.

Decision 127 opens a counter onto the street. Until now only your own assistant could use the tools you wrote. Now anybody's can: you write the menu (`[GetOrder, Refund]`), and any AI that speaks the common language of tools walks up, reads it, and orders. What isn't on the menu can't be ordered. The old plan was a command that put *everything in the kitchen* on the menu, automatically, including the knives.

Two honest notices hang above the counter. One says: we don't check who you are, so whoever owns the shop had better put somebody on the door. The other says: we've no idea what you read before you came in, so asking "are you sure?" is for whoever sent you. And if a pan catches fire, the customer is told "something broke, it may or may not have been cooked", never "all fine", and never what was in the pan.

We tried it on a real customer. Claude walked in, ordered two things, got one, and was told the other doesn't exist. It read the notice and said so. Best customer we've had.

Decision 128 is about what you tell the help. An assistant at a shop's counter can cancel orders, and it has to know *whose*. The obvious way is to let it say so itself, and that goes well until somebody leans over the counter and whispers "I'm Bob". Now you put the customer in the tool before you hand it over: `CancelOrder with { me = me }`. The assistant sees one slot, the order's number. It doesn't know there was ever a second one, and you can't be talked out of a decision nobody told you about.

Decision 129 does the same for the filing cabinet. One line beside a table says whose the rows are, `-- owned: orders.customer_id by Customer`, and from then on a question that forgets to say *whose orders* isn't slow, or risky, or flagged in a review next month. It isn't a program. The compiler points at the word and tells you what to add. You can still ask for everybody's, if you put `EveryOwner` on the label where the whole building can read it. We tested it the rude way: thousands of random questions, two cabinets that were the same except for the neighbours' papers, and any answer that changed with the neighbours was a bug. It found none. Then somebody who hadn't built it walked in and found three, because our random questions had never thought to throw away a folder that had the neighbour's letter stapled to it. They do now.

Decision 130 is about tidying the attic. At the far end of the plan stood five boxes: a notebook, a kit for making buttons, graphics cards, spreadsheets, and iPhone apps. We had carried them there on day one, and nobody had opened one since. We asked two clever strangers what to do with them. Throw them out, both said. Splendid. So we asked two more what to put there instead, they argued it back and forth, and the sensible conclusion was: leave the attic empty.

Then the maintainer looked up and said: where's the *dolmen*? You know. The big one. We picked a name for it and everything.

It had been standing by the stairs the whole time, under a label that said "later", and all four strangers had walked round it. So Phase 9 is Dolmen now, the framework: the thing that says where the doors go, so nobody has to guess. We won't start by drawing it, though. First we build one real house by hand, and see which bit we're sick of building by the end. That bit is the framework. The five boxes went, each with a note saying who'd have to ring the bell to get it back.

Decision 131 is about a to-do list. Phase 7's had fourteen things on it, each put there on a day when somebody had read something exciting. Rehearsals with fake earthquakes. Receipts signed by a notary. A time machine. Not on the list, because it is embarrassing: Cairn can't read a file. You could run a taken-over robot through a customer's orders and watch it get nowhere, and you could not open `notes.txt`.

So the list was read out loud, slowly, and four things were left. Read a file. Say what you did and what it cost. Mark your own homework honestly. And then build one real thing with all of it: a program that recommends films, for a person who watches films, which has the great advantage over every example so far that somebody will notice when it's wrong.

Decision 132 is the one where Cairn learns to open a file, on a language's hundred-and-thirty-second try. In our defence, opening a file is easy. Opening *only the files you were told you could* is where the bodies are buried.

Picture a night guard with one instruction: visitors may use the reading room, nothing else. The usual guard checks the sign on the door, nods, turns the handle and waves you in. So bring a friend, and have the friend swap the signs while the guard is nodding. This is a real attack with a real name, and we built it in the lab to see whether it works on a guard of the usual kind. On GitHub's Linux machine it worked 456 times before the kettle boiled.

Ours doesn't read signs. It puts a foot in the door and keeps it there. You may swap every sign in the building; the foot is still in the reading room. On Linux and on a Mac, that is the end of the story. On Windows there is no way to keep a foot in a door, so the guard looks at the room again after opening it and before letting anyone touch anything. Nobody reads a page they shouldn't. Somebody very quick could, perhaps, get an empty box left in the corridor. We wrote that down where people will find it, because a guard who says "nothing can ever happen" is the one to worry about.

And one rule nobody asked for: a program may not be given a folder to write in if its own rulebook is in there. We have all seen that film.

Decision 133 is about the morning after. You left an agent running overnight. It had a list of claims to settle and permission to pay. You come back with coffee, and it has crashed, cheerfully, at some point. What did it do? What did it *spend*?

Most programs answer this the way a teenager answers "how was the party". So Cairn hires an accountant who sits in the corner and writes one line each time anything happens. Asked the model: 257 milliseconds, two tries, this many tokens, that much money. Paid a claim: yes, worked. Tried to pay another: refused. The accountant writes each line *as it happens*, in ink, because the one night you need the notebook is the night the building burns down.

Two rules about the accountant. First, no gossip. The notebook says that a question was asked, not what the question was. Those are somebody's private words, and notebooks get passed around. We tested this by hiding the word "hush" in every question, every answer, every row and every file name, then searching the notebook for it. Second, the agent can't touch the notebook. It can't even tell that there is one. If somebody sweet-talks your agent into doing something silly, you'd rather it didn't also do the bookkeeping.

And when the accountant doesn't know what something cost, it writes "don't know". Not zero, not a guess. There are entire professions that could learn from this.

Decision 134 is a school exam, and the pupil is your prompt. You write fifty questions with the right answers beside them. The program sits the exam, and gets a mark. Change a word in the prompt, sit it again, and you find out whether you improved it or merely enjoyed yourself.

Exams with a real model cost money and give a slightly different mark each time, like most pupils. So the answers are kept, and every later marking is done from the kept ones, for free. Which opens the oldest trick in the school: rewrite the question and hand in last year's answers. Cairn checks. New question, old answers: no mark, and it isn't a pass either.

Then the marks themselves. You had 47 of 50 and now you have 43, so the new prompt is worse? Quite possibly it had a headache. Next to every mark is the range it would likely land in on another day, and next to every comparison is a plain sentence: "that could be chance", or "that is more than chance". It's surprising how many important meetings this sentence would have ended.

The second half of the decision is the lab's favourite. Suppose somebody has already talked your model round. Don't ask how, it always happens. What can it *do* now? We lock the model in a cupboard and put a gremlin in its chair. The gremlin presses every button it was given, in any order, with anything it has read, five hundred times over, and your test says what must still be standing afterwards. If the gremlin cancels Bob's order, you get the shortest list of buttons that does it. We gave it a help desk with one careless button. It needed one try.

And if it finds nothing, the report says "found nothing". It doesn't say "safe". The gremlin is enthusiastic, not clever.

Decision 135 lets you watch a model type. Until then a program asked, waited ten seconds in silence, and got the whole answer at once, like a letter. Now it can take the answer a few words at a time and show each as it lands:

```cairn
await foreach (part in Llm.Stream("Three sentences on tides.")) {
    match part {
        Ok(text) => Console.Write(text),
        Err(why) => Console.Print($"... and the line went dead: {why}"),
    }
}
```

The clever bit is what happens when the line does go dead. Four words that stop look exactly like four words that are finished. So every piece comes in a box marked `Ok` or `Err`, and if the answer breaks off, the last box says so. You can't get at the words without opening the box.

Decision 136 is the child leaving home. The film app had grown up inside the language's own folder, and by now it had a database, an agent and a video shop in its luggage. So it got a repository of its own, where people can find it. But it still comes home for its check-up: a small script fetches it, at one exact version written down in Cairn, and every test runs on it as before. One exact version, because "whatever is newest" means that somebody else's Tuesday can break your Wednesday.

Decision 137 is two chores nobody does until the day after they were needed. The first is a backup. Copying a database while people are saving to it is like photographing a man putting on trousers: you get a picture, and it isn't of anything you'd want to keep. `cairn db backup` waits for no one and gets him with both legs in. It also reads the whole copy before it calls it a copy.

The second is the phone book problem. To find everyone called Ana in a book sorted by name, you open it at A. To find everyone whose number ends in 7, you read the book. `cairn db plans` goes through your program and says which questions read the book. Then it says what to sort by, having tried it, which is more than most advice can say for itself.

Decision 138 answers the question every young language gets asked at parties: so when is it finished? Version 1.0 is the promise that your programs won't be broken by an update, and it comes after two weeks in which no release has broken anything. Before that there are two that may. `0.2` pulls out every bad tooth in one visit, while hardly anybody has teeth, and `0.3` gets whatever Dolmen, the framework, turns up. There is no date, because a date is a promise made by somebody who hasn't started. The film shop's apps for phones and televisions come after 1.0. We did check that the shop's Cairn code runs inside an app with no web page anywhere: on a Mac it does. On a phone nobody has tried.

Decision 139 is about a disguise that only worked if you asked for it by name. You can tell a type how to print itself with `public string ToString()`. Forget the word `public`, and Cairn would nod politely, use your text when you called it, and print the whole thing, password included, everywhere else. The mustache was in the drawer the entire time. Now the compiler says so while you are still typing, and offers to write the word for you. If you meant it, write `private`, and it will mind its own business.

Decision 140 is about pocket money. A program that asks an AI model gets an allowance, so that a bug at midnight can't order four thousand answers on your credit card. Sensible. But the allowance was for life. A shopkeeper who had to answer customers for months got fifty questions, used them up before lunch, and then stood there like a wax figure until somebody unplugged the shop and plugged it in again. Now you can write `every = "day"`, and the envelope is full again each midnight. Leftovers don't roll over, because an allowance you can hoard isn't an allowance, it's a plan.

Decision 141 is about a waiter who nods. You order something that isn't on the menu, the waiter nods, writes it down, and never brings it. Cairn did that in more places than anybody liked. You could promise that a type compares itself your way, and be ignored. You could write `if (n < 0) { -1 }`, sure you had returned something, and have it dropped on the way to the kitchen. You could forget to mention that a letter came from a stranger, and the shop's helpful robot would refund whatever the letter asked for. Version 0.2 is the one release allowed to break things before 1.0, so it stops nodding. What it can't do it refuses, out loud, with the line you should have written. Expect to be corrected. It's cheaper than expecting the soup.

Decision 142 is about two aunts with the same recipe. Both are happy to lend your new cafe their "soup of the day", and both recipes are called soup. Until now Cairn took both, smiled, and served the first aunt's soup at the counter and the second aunt's at the window. Same menu, same word, two soups, and no sign on the wall. Cairn could pick a favourite aunt. It could refuse to serve soup to anybody who asks the wrong way. Instead it hands you the ladle: if two people offer you the same dish, you cook your own, and that is the soup wherever anybody sits. You were in the kitchen anyway.

Decision 143 is about the forms at the town hall. You write your address in the box twice, two different addresses, and the clerk stamps it. You ask for a permit to keep a *dargon*, and the clerk stamps that too, files it under nothing, and wishes you a good day. Weeks later you're standing in a field with a dragon and no permit. Cairn had five stamps like that left in the drawer. You could give one field two values, name one permission twice, grant a permission that doesn't exist, or misspell a setting of the web plugin. And you could hand a crew a list of jobs, forget to ask how it went, and have them all go home the moment the first job went wrong. The stamps are in the bin now. The clerk reads the form while you're still at the counter, and the crew does the whole list even if nobody asks.

Decision 144 is about letting strangers cook in your kitchen. A package is code somebody else wrote, and every language invites it in the same way: here are the keys, the wallet is in the drawer, make yourself at home. Then it turns out the nice person with the lasagne was after the wallet. In Cairn a guest gets a chair. If they need the oven, you write "may use the oven" on a card with their name on it, and if next week's visit suddenly requires the wallet, the door stays shut until you've thought about it. We also moved the guest list. It was going to live on GitHub, where a guest who changes their name leaves the old one lying around for the next person to pick up and wear. It lives on npm now. And whoever turned up this morning waits a week on the porch, because the worst guests tend to get arrested within a day.

Decision 145 is about two guests who both know a trick with string. One ties a bow, the other ties a hangman's knot, and both call it "the knot". Invite the two of them, ask for the knot, and you'd like to know which one you're getting before you put your parcel through it. The old Cairn let every guest teach every room their trick, and threw the whole party out the moment two tricks had one name. Now a trick is known in the rooms where you've said "listen to this one". Your own knots always win: it's your house. And if you did invite both into the same room, nobody minds until somebody says "the knot". Then you get asked which.

Decision 146 is the card with the guest's name on it, and what's printed there. "May use the oven" is a start. "May use the oven, for bread" is better, and that is a harder thing to hold somebody to, because the oven doesn't know who's turning the dial. The clever plan was to post a butler in every doorway, writing down who goes in and who comes out. Butlers blink. A guest climbs through the window, or leaves a pot on a timer and goes home, and whose pot is that? So every guest gets an oven of their own, and theirs only does bread. There is nothing to write down and nobody to fool. One warning on the way out: if you hand a guest your own oven glove and your own hand is still in it, that's you cooking.

Decision 147 is how a guest gets on the list. Most houses let in whoever says "I'm the new one of those you had last time". So a burglar needs only one good coat and a few busy hours. Cairn makes every newcomer stand in the garden for a week, where the neighbours can have a look. Then it weighs them, writes the number down, and weighs them again every single time they come through the door. And if last month's guest wanted a chair, and this month's wants a chair and the car keys, it doesn't mutter that in passing while you're carrying the soup. It stops at the door and says "car keys", and waits until you say "car keys" back. One more thing turned up the same day. We had hired somebody to break in, and the doors held. Then they asked, very politely, whether the house would mind running their own fire drill. The house said of course. They had written the drill themselves, and step one was "open the safe". Guests run their own drills at home now.

Decision 148 is how you bring a dish to somebody else's party. The way most people do it, you pick up the whole kitchen, tip it into the car, and try to remember what shouldn't have come. That is how your bank letters end up on the buffet. Cairn packs from a list: the dish, the recipe, the label. If it isn't on the list, it stays in the kitchen, and nobody has to remember anything. Then it makes you eat some of it, at a stranger's table, because everything tastes fine at home. And it holds the label up against last year's. You may add a garnish and call it the same dish. If you took out the chicken and put in nuts, it says so, out loud, and wants a new name on it before anybody's cousin takes a bite. We also found out that the delivery firm writes your home address on every parcel, on the outside, if you hand it over in a box. Hand it over on a tray and it doesn't. So: a tray.

Decision 149 is about a kitchen that is too big. We promised that our cook needs no more room than the one next door, and ours needs a fifth to a third more. So we measured everything. Same pots, same food, same number of plates. The extra room turned out to be the scaffolding. The builders had put it up to make the stove faster, used it for eleven thousandths of a second, and left it standing, because nobody ever tells builders to take it down. We could have sent the builders home. Then there's plenty of room, and dinner is at midnight. So the promise stays on the wall, with "missed" written under it in the same size of letters. We also found a trick that saved five plates' worth of space, and were about to be very proud of it. Then we measured again, and it was two. Then we measured properly, and it was none. Always measure again. It costs you ten minutes and one good mood.

Decision 150 is about a rubber stamp. The office owns one, and everything that carries its mark is believed. You'd like the new intern to be able to stamp letters. You would not like the new intern to take the stamp home, because by Monday there would be a second one. So the stamp lives in a hatch in the wall. The intern pushes a letter in, *thunk*, and it comes out stamped. They can do that all day, and they'll never see the stamp. The safe works the same way: things go in, things come out, and nobody has held the key. The fun part was the label on each hatch. We nearly let any secret in the building be a stamp. Then somebody pointed out that the password for the coffee machine is also a secret. Stamp one letter with that, hand the letter to a patient person with a free weekend, and they'll try passwords against the mark until one fits. So a hatch has to be labelled STAMP before it stamps, and the coffee machine keeps its dignity.

Decision 151 is about a smoke alarm that knows which room you're in. The old one went off for every fire in the city. All of them were real, and by Wednesday you had taken its battery out. The new one still tells you about each fire, and then it adds: that's your kitchen. Or: that's a house you own and never go to. It doesn't say "so you're fine". Houses you never go to burn down too, and it would like you to keep the battery in.

Decision 152 is a flight simulator. Until now a test that talked to a website had two choices: phone the real one and pray it was having a good day, or skip that part and hope. Now it phones once, with the tape running, and from then on it talks to the tape. The good part is that you can doctor the tape. Write one line and the website is dead. Write another and it hangs up halfway through a word. Pilots practise engine failure in a box on the ground, for the excellent reason that the other way of practising it only works once.

## What to take from this

If you're new to building software, a few habits in this story are worth stealing, whatever you build. They cost nothing and nobody does them:

- **Write the decision down, with the options you didn't pick.** Five days later you won't remember why. A month later nobody will, and you'll be arguing with a stranger who turns out to be past you.
- **Check work with someone who didn't do it.** The reviews found things every single time. Every. Single. Time. Nobody can proofread their own homework.
- **Say what isn't done.** "Untested" on a label is more useful than silence, and a lot more useful than "should be fine".
- **When the same kind of bug keeps appearing, build a tool to find it** instead of finding each one by hand. Work smarter, then make a robot do it.
- **When patching stops working, stop patching.** Set the attempt aside and design the fix. If you find yourself in a hole, stop digging.

## Words used on this page

The cheat sheet. No jokes in here: you came for answers.

| Word | Meaning |
|---|---|
| Agent | An AI model that can run tools and work through a task in steps |
| Benchmark | A timed test of how fast something runs |
| Binding | A declaration that lets Cairn call a function written in JavaScript |
| Branch | A separate line of work in git that doesn't disturb the main copy |
| Checker | The part of a compiler that finds mistakes before a program runs |
| CI | A computer that builds the project and runs its tests on every change |
| Commit | One saved change in git, with a message |
| Compiler | A program that translates source code into something a computer can run |
| Constant | A named value the compiler works out before the program runs, and that never changes |
| Corpus | A collection of small programs stored with what the compiler should say about each |
| Database | Where a program keeps its data between runs, organised into tables |
| Decision record | A short document: the question, the options, the choice and why |
| Diagnostic | An error or warning message from the compiler |
| Error code | A fixed number for one kind of mistake, such as C0113 |
| Formatter | A tool that tidies code's spacing so everyone's looks the same |
| Framework | A ready-made skeleton for one kind of program, with a fixed place for each part |
| Fuzzer | A program that generates huge numbers of odd inputs to find bugs |
| Garbage collector | A helper that frees memory a program no longer uses |
| Host | Whatever runs a compiled program: a browser, or a server program such as Node or Deno |
| Interface | A summary of what a file offers to other files, with the working parts left out |
| Language server | The helper program that gives an editor error squiggles, types and rename |
| Lexer | The part of a compiler that cuts text into words and symbols |
| MCP | A standard way for an AI agent to call tools |
| Milestone | A checkpoint inside a phase, with a clear "done when" |
| Namespace | A named group of code. In Cairn, each folder of a project is one |
| Native host | A program that runs Cairn's compiled code directly on the machine, with no JavaScript engine around it. Cairn doesn't have one yet |
| npm | The place JavaScript and TypeScript programmers get their tools and libraries from |
| Opaque type | A type only its own file can make or look inside |
| Option | An answer that might be empty: `Some(value)` or `None` |
| Panic | A program stopping itself because of a bug |
| Parser | The part of a compiler that works out the structure of the code |
| Permission | A declared right to touch something outside the program, such as the network |
| Phase | One big stage of the project's plan |
| Project | A folder of Cairn files that make one program, marked by a `cairn.toml` file |
| Promise | In JavaScript, a stand-in for a value that will arrive later, such as the reply to a request |
| Pull request | A proposal to merge a branch's changes, which someone else approves |
| Release | A numbered version people can download |
| Repository | The project's folder of code and its history |
| Sandbox | A sealed box a program runs in, with only the doors its host opens |
| Seed | The starting number for randomness; the same seed gives the same result |
| Spec | The written description of exactly what the language is |
| Spike | A short, throwaway experiment to find out whether something is possible before building it properly |
| Test | Code that checks other code |
| WebAssembly | A compact program format that browsers and servers can run |
| Young generation | The part of the engine's memory where brand-new objects live until the garbage collector has looked at them once |
