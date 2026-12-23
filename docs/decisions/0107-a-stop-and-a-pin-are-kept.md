# 0107: a stop stops, and a pin holds

- Status: accepted (v0); it adds to what [0084](0084-a-stop-lets-requests-finish.md) says a stop does
- Date: 2026-12-23

## Context

The review that led to [0106](0106-no-errors-means-it-builds.md) named two more things that v0.1.0 shouldn't ship with. Both are a promise made to whoever runs Cairn, and quietly not kept:

1. **A service with a handler in an endless loop could be ended only by `kill -9`.** A program has one thread, and a handler that computes without pausing holds it, so the loader never hears `SIGINT` or `SIGTERM`. `cairn run` handed the signal on and waited for ever, at a terminal too, where a second Ctrl-C did nothing either.
2. **The GitHub Action pinned to a release downloaded the latest one.** `version` was `latest` unless given. Someone who pinned the Action, by tag or by commit, had pinned its scripts and not the compiler they run.

## Options

For the stop:

**A. `cairn run` ends a program that has gone quiet.** The command is a process of its own and hears the signal.

**B. A check in every loop**, which the compiler adds. It would work under every host, and every loop of every program would pay for it.

**C. A thread in the loader that watches the first.** It can tell that the program is busy, and not that it was told to stop, so it could only end every program that computes for long.

For the pin: name the version in the Action's file at each release, or work it out from what the Action is pinned to.

## Decision

1. **`cairn run` ends a program that serves and doesn't answer a stop** (option A), the native command and npm's:
   - when it has shown **no sign of life for 10 seconds** since it was told to stop, the time 0084 gives a request in flight;
   - or when it is still running **a second after it was told a second time**, which is what a second Ctrl-C has meant since 0084.

   It says why, and the exit code is the signal's, 130 or 143. A handler that computes for less than that is heard out: its answer goes out and the program stops cleanly.
2. **The sign of life is a file** in the run's own folder, which the loader writes when it starts to serve and twice a second from the stop on. A program that doesn't serve writes none, and is never touched: the signal ends it by itself, as it always did. Where the file can't be written, as on a full disk, it is taken away, and the program is left to end by itself. Time in which the command itself was held up, by Ctrl-Z or a paused container, isn't counted.
3. **The Action uses the release it is pinned to.** A tag `vX.Y.Z` is that release; a full commit is the release made from it, asked of GitHub. A commit no release was made from is an error, not the latest, and so is part of a version (`v0.0`). Where the runner doesn't say what the Action is pinned to, the name of the folder it was unpacked in does. At a branch it uses the latest, and a notice says so. `version` wins over the pin.

## Why

- **Only a process outside the loop can end the loop**, and there was one already, waiting.
- **Going by signs of life, not by a clock alone,** leaves a program that is stopping slowly on purpose, such as one that writes its totals after `Http.Serve`, all the time it needs.
- **A pin is a security control.** People pin so that a release they haven't looked at can't run in their CI. Releases and their tags can't be changed here, so tag, commit and compiler now stand or fall together.

## Consequences

- After a stop, a program that computes for ten seconds without pausing, in a handler or after `Http.Serve`, is ended where it used to be waited for.
- Workflows pinned to v0.0.68 or later stay on that compiler until the pin is moved. Those pinned earlier still get the latest.
- **A built program started as `node service.mjs` has no command above it**, so a loop there is ended by what runs it, after its grace period: Docker, Kubernetes and systemd all do.

## Open

- **A loop takes the whole service with it while it runs**: the other requests wait. A time or step limit for each request would end the one that loops; that is a design of its own, after v0.1. Until then, a health check is what notices.
- Windows has no such signals; Ctrl-C there goes to the program, and a loop is ended from the Task Manager.
