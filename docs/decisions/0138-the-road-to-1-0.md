# 0138: the road to 1.0, and phones and TVs after it

- Status: accepted (v0); it puts a breaking release between Phases 7 and 8, and changes what brings native apps back in [0130](0130-phase-9-is-dolmen.md)'s table: 1.0, and not a host without JavaScript
- Date: 2026-12-29

## Context

The maintainer asked when Cairn gets to 1.0, and nothing written down answered. [What v0.1 promises](../promises.md) ends at `0.2`, and the roadmap at Phase 9. A plan (finish Phase 7, packages, `0.2`, Dolmen, some months of users) went to an independent agent, whose [report](../research/2026-12-29-road-to-1-0.md) agreed that it should have no date and disagreed with its order.

The same day the maintainer asked for the film recommender as an app on phones and on a TV with Google TV, and not as a web page in a wrapper: should Cairn have a framework of its own for that, as C# has .NET MAUI? Two more agents looked, [one at what it takes](../research/2026-12-29-native-apps.md) and [one at whether it is worth it](../research/2026-12-29-native-apps-framework.md). The maintainer then put the apps off until Cairn is stable. So "stable" needs a meaning.

## Options

**When what breaks programs is changed.** After packages, as the plan had it; or before them, while there are no packages to break. The report is for the second, and for a second breaking release after Dolmen, since a real framework will show what is wrong with the language.

**How long nothing may break before 1.0.** Six months, as the report would have it; or two weeks, which the maintainer chose.

**Native apps.** A framework of Cairn's own that drives each system's controls, or draws its own; a web page in a wrapper; or Cairn as the part that thinks, inside apps whose screens are written in Kotlin and Swift.

## Decision

The maintainer chose the order and the two weeks on 29 December 2026. The checks in point 4 are the report's.

1. **The order.**

   | | Step | What it is for |
   |---|---|---|
   | 1 | Finish Phase 7 | Its security audit and readiness score included |
   | 2 | `0.2` | Everything on the list of what has to break, in one release |
   | 3 | Packages (Phase 8), their rules first; and look for people to use Cairn | Two packages that both extend `string` need an answer before anybody publishes one |
   | 4 | Dolmen (Phase 9), then `0.3` | The framework shows what is still wrong, and `0.3` changes it |
   | 5 | Two weeks in which nothing breaks, then `1.0` | |
   | 6 | Apps for phones and TVs | |

2. **1.0 comes when two weeks have passed since the last release that could break a program.** Another such release starts the two weeks again. It doesn't wait for people outside the project to use Cairn: the report would have five projects by people nobody asked, and the maintainer, asked about it, said that two weeks is enough. Looking for people is a step on the way all the same.
3. **No date is given.** A step is finished when it is finished.
4. **1.0 promises that programs keep building and keep meaning the same, so whatever would make that false is settled first:**
   - The library can grow without breaking a program that has added a member of the same name itself.
   - Nothing is accepted and then ignored. An interface works, or is refused.
   - Packages have their rules, and a way to say that an enum of theirs may grow.
   - There is a way to change the language later, an edition, or a record that says there is none.
   - Every push builds the programs of older releases, and they do what they did.
   - Two security audits in a row find no new High.
5. **What has to break is kept in one list,** in [the road to 1.0](../road-to-1.0.md), with where each step stands. A record can't be added to and a list has to be.
6. **Apps for phones and TVs begin after 1.0,** the film recommender's first. What is known of phones and TVs is looked up again then, and the reports' best start is Cairn inside apps with native screens. Cairn gets no app framework of its own unless two real apps repeat the same screen code, which is 0130's rule for a UI framework too.

## Why

- **Breaking costs least now.** No package exists that a change to the language could break, and `0.1` gets no fixes once `0.2` is out, so whoever moves should have to do it once.
- **There was no list.** What has to break was spread over the "Open" parts of the records.
- **Two weeks proves less than six months, and that is known.** What it can show is that the last release holds under the project's own checks. It can't show what strangers would have found: a hole in how tests are given permissions was there for thirteen days before one of the project's own agents saw it. So the checks in point 4 carry the weight, and not the calendar.
- **Apps on moving ground are written twice.** Their screens would be Kotlin and Swift, so most of the work wouldn't try Cairn at all.
- **A framework for apps is more than one person can keep.** Companies build these and still hand them on, the reports found, and MAUI itself doesn't list Google TV.

## What was tried

The film recommender's module, unchanged, ran inside a small Swift program on a Mac (macOS 26.5, JavaScriptCore, no web page). It was ready in 40 ms, and a question took 0.17 seconds. With the engine's compiler switched off, which is how an iPhone is expected to run it, that question took 1.6. The host had to supply a few small things, such as text to bytes and back, and random numbers.

So a host without JavaScript, which 0130 asked for before native apps could come back, may not be needed: Apple's systems carry an engine that an app may use, though Apple doesn't promise WebAssembly in it on an iPhone, and Google has a library for the same on Android, which nobody here has tried. **Nothing has run on a phone or a TV.**

## Consequences

- The roadmap, the README, the guide and chapter 7 say what comes after Phase 7 and after 1.0.
- The checks that need building (older releases' programs on every push, first of all) are work for before `0.2`.
- Nothing is created, registered, posted or published by this record. Asking people to try Cairn, or to try to break it, waits for the maintainer's word each time.

## Open

- **What 1.0 calls a preview.** The report would leave out what still moves: the AI library, agents, MCP, the page library, Dolmen, trace formats. The AI library is what Cairn is for, so that is a choice for when 1.0 is near.
- Who could publish a fix if the maintainer couldn't, and which versions get one.
