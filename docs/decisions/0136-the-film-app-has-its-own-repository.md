# 0136: the film recommender has a repository of its own

- Status: accepted (v0)
- Date: 2026-12-28

## Context

The film recommender has been in `apps/films` since 5 December ([0051](0051-the-standard-library-list.md)), as [0041](0041-questions-and-promises.md) proposed, so that CI would run it. It was a few files then. [0131](0131-phase-7-plan.md)'s fourth milestone made it an application: a database, an agent, a page of a dozen files, and answers a model was paid for.

When it had been built, the maintainer asked whether it was a good idea to have it in the language's repository at all, and whether other languages do. They don't. [Rust's](https://github.com/rust-lang/rust/blob/main/src/tools/cargotest/main.rs) has a list of programs, `ripgrep` among them, each with its address and a commit, which its checks fetch and test. TypeScript's samples had a repository of their own.

Nobody who installs Cairn was ever given the app: it isn't in the npm package, nor in any file of a release. Whoever clones the repository was.

## Options

**A. Leave it in `apps/films`.** Nothing to do, and a change to the language and to the app land together. The app can't be starred, forked or found as what it is, and it can't be published as a site beside the Rust version's.

**B. A copy in each.** Two of everything, and one of them out of date.

**C. A repository of its own, which Cairn's checks fetch at a commit written here.** A change that breaks the app still fails Cairn's checks. A change that the app has to follow takes two steps: the app first, then the commit. Chosen.

**D. A git submodule.** The same, with git's own way of writing the commit down. Everybody who clones Cairn then meets it, and most would have an empty folder and wonder.

## Decision

- The app is at <https://github.com/sanjay-bhat/film_recommendation_engine_cairn>, and its [site](https://sanjay-bhat.github.io/film_recommendation_engine_cairn/) runs its Cairn code in the visitor's browser.
- `scripts/fetch-films.sh` puts it in `apps/films`, which git ignores, at the commit the script names. It asks for that commit by its whole hash, so what comes is that commit or nothing, and it leaves alone a folder that holds anything else or has changes of its own.
- CI, the site's build and `scripts/check.sh` run it first. Three of the compiler's and the command's tests read the app: without it they are skipped, and in CI they fail.
- Moving to a newer commit is a change here like any other, with every check run on it.

## Why

- It keeps the language's repository about the language, which is why [0044](0044-a-framework-for-ai-services.md) gives the framework one of its own.
- What proved useful stays: a whole application, checked, tested, scored and clicked through on every push.
- A commit's hash and not a branch: what Cairn's checks run can't change under them, and a push to the app can't break Cairn's.

## Consequences

- Cairn's history keeps what was in it: a little over 1 MB of its 61. It isn't rewritten, since every release is tied to its commit.
- Cairn's checks need GitHub to answer for the app as well.
- The app's own pull requests are checked with the released Cairn, not with the one being worked on.
- The comment that shows what a change can reach now covers `examples/18-help-desk` in the app's place.

## Open

- Whether other people's programs are fetched and tested the same way, once there are some.
