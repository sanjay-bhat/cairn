# Threat model: code mode

What a host running a model's program through `cairn-lang/codemode` can rely on, what that rests on, and what it doesn't claim ([decision 0095](decisions/0095-ideas-from-rattle.md), after Rattle's threat model). Code mode is [decision 0093](decisions/0093-code-modes-runner.md); the spec's account is [chapter 5](../spec/05-ai.md#code-mode). It began with Phase 5's code mode, and has grown with what came after: a program with the network, an agent, files, a database or a server has a section of its own below. Every search for holes so far has found something, so expect more.

## The adversary and the promise

- **The adversary is the model's program**, and the `uses` line the model wrote for it: wrong, careless, or written by a model that read an instruction planted in a tool's answer. So is everything a tool server says: its tool list (names, descriptions, schemas) and its answers.
- **The promise is the host's grant.** The host writes it; the model never does. A program is granted tools and nothing else (a tool, a server, or `Tool`), and whatever its `uses` line says, it can call only what the grant covers. The model can't water the promise down, because it doesn't write it: a program whose `uses` reaches past the grant is refused before any of it runs.
- **Out of scope:** a hostile host, hostile code in the host's own tool functions, a hostile build of Cairn or of the JavaScript engine, and an attacker on the host's machine.

## What a run guarantees

Given that the trusted parts below are right:

- **No call outside the grant.** Every tool binding the instance holds refuses a call the grant doesn't cover without reaching the server, and the runner checks the grant again before each call it makes.
- **Nothing but tools.** A program that declares an `extern` is refused before it runs. The instance is given no module but the tools' (`tools:<server>`), each filled only with that server's tools, with no prototype to read others from; it has no network, files, clock or randomness except through a tool.
- **Refusal before running,** with the line that needs each tool: a program whose `uses` the grant doesn't cover, one that reaches a tool whose pinned definition changed or went, and, in a replay, a trace of another program, compiler or tool.
- **Budgets:** steps (the program's own control flow, counted the same on every run), calls (each limit by tool, server or `Tool`, 10,000 in all unless the host says; a call past it isn't made), the characters they send, output, buffers, and unless it is inline, time and other memory. Calls and what they send are held to theirs where the program runs, so a call refused there costs the host nothing but a line in `failures`, for the first hundred.
- **A process of its own.** Unless it is inline, a program runs in a process started for it, with an empty environment, and killed when the run is over. One that makes V8 give up, or starts something V8 can't interrupt, ends its own process and never the host's. A run may use twice `memoryMb` and some 200 MB more before it is ended, so a host that runs many at once has to count them.
- **A check that ends.** A program is checked in a thread of its own, for at most `checkMs`, and one over 128 KB isn't read: a program written to be slow to check gets an error, and the host's own thread goes on. Checks wait for one another, so programs from many people need several runners, or a small `checkMs`.
- **A call the host asked about is made only on a yes** (`approve`, [decision 0097](decisions/0097-a-host-approves-a-call.md)): anything but `true` is a no, the arguments shown are the ones sent, as one text that every reader reads the same (one that names a property twice, or holds a number JavaScript can't, is refused), with every character that can't be seen written as its escape, and a yes that comes after the run has ended, or its time has, calls nothing. How often a person is asked is bounded only by `budget.calls`. The run's clock waits for the answer, but not for a program that keeps busy meanwhile.
- **An option the runner doesn't know is refused,** by name, before anything runs: a misspelt `approve`, limit or `live` would hold the program to nothing. So is anything where an object of options belongs that isn't one (`budget: 50`, a `Map`, a promise). Since v0.1.12; before it, all of these were passed over.
- **Replay calls nothing:** a replay answers every call from the trace, in the order the answers came, and stops (`diverged`) where the program and the trace part.

## What is trusted

- **The loader's binding of each tool** (`codemode-worker.mjs`) and the runner's check on each call (`codemode.mjs`). This is the promise's base: small, and read on its own.
- **WebAssembly's isolation and the JavaScript engine** that runs the instance (V8 under Node), and Node's processes, worker `resourceLimits` and timers for time and memory. The process is there to contain a crash or a hang. It isn't a sandbox against an attack on V8 itself: it runs as the host's own user, with that user's files in reach.
- **The compiler's checks** for the refusal before running: the `uses` rule (a function's calls stay within its clause, and the program's within its `uses` line) and the reach report. They are trusted to say why, not to hold the promise: a call they missed is still refused by the loader.
- **The generated tools file**, which the host reviews and keeps: its pins hold a server to the definitions the host approved, and its doc comments are the server's words with invisible characters removed.
- **The host's own tool functions**, which do whatever a granted call asks within their own checks.

## What isn't claimed

- **That a granted tool isn't misused within its grant,** where the host doesn't ask. A program granted `Mail.Send` may mail anyone unless `approve` is given and says no; limits on what a call may do are policies over the call log ([decision 0095](decisions/0095-ideas-from-rattle.md), P-9), not built yet.
- **Time and memory inline.** With `inline: true` only steps, calls, what they send, buffers and output are limited, the check runs in the host's thread, and steps count the program's own loops and calls, not the standard library's: `"ab".Repeat(20000000)` followed by `Replace` calls ran for 12.7 seconds at one step (review of 21 December 2026). Run untrusted programs in a process of their own, the default.
- **What a tool's answer says.** An answer is data; a program that follows an instruction in it is caught only if that instruction needs a tool the grant doesn't cover.
- **That a call can be called back.** A run that is stopped (time, memory, a panic) stops waiting; a tool already working goes on. `result.failures` lists such calls, marked `made`.
- **What a tool's error says.** Its text goes to the program as it was thrown, and so can the reason a person gave for a no. A host that puts a secret in an error has given it to the program, and to the model.
- **What the program prints.** Its output goes back to the model and may carry text a tool gave it.
- **How a server reads two names that differ only in case.** `{"to":"a","To":"b"}` inside an argument given as JSON text is sent as written, and a server that ignores case may take either. A person asked to approve it sees both.
- **That a trace is what happened.** A trace isn't signed. Whoever can change the file can change the answers recorded in it, and a replay gives the program those answers without knowing. Keep a trace where only people you trust can write it, and don't take one from a stranger as proof of what a run did.
- **Side channels,** and how long a run takes within its budget.

## Readings that mislead

Text that can read unlike what it does, and what Cairn does about each:

- **Invisible characters** (direction marks, zero-width characters, tag characters, variation selectors but U+FE0F) in a program are error C0126, and in a string warning C0127; in a tool list, a name holding one is refused and a description has them removed.
- **A comment inside an interpolation's `{ }`** would read as hiding the code after the hole, which it doesn't: error C0128.
- **A server's words** are only ever doc comments, and a description line that starts "The server says", as the generator's own hints do, is quoted.
- **`uses Tool`, or a server's name,** covers every tool it names, now and in later versions of the file; a grant says the same. Grant single tools where that matters.
- **Two servers can make the same record's name** (`a` with a tool `b_x`, and `a-b` with a tool `x`): the runner refuses the pair, saying the name is declared twice, and the fix is to rename a server.

## Known holes

- The runner trusts the build of the program it checked: the compiler and the loader are one release, and a host that mixes releases mixes promises.
- A Workers adapter isn't built: the spike runs a program in a worker made by a worker loader under the pinned `workerd`, not on Cloudflare itself.
- The memory a check may take is bounded only by the compiler's own, a gigabyte, not by the run's `memoryMb`.
- `memoryMb` holds a program's objects and its buffers each, so the two together can take twice it.

## A project that isn't yours, before it is run

Looking at a copied project ought to be safe: `cairn check`, `build`, `types`, `fmt` and `fix` run nothing of it. (`cairn test`, `cairn eval` and `cairn run` do run it, on the grants in its own `cairn.toml`.) A copy brings its links with it, so:

- **What a command makes goes into a file of its own, never through a link.** `cairn build`, `types`, `tools` and `init --agent` refuse where there is one, whatever it leads to. What they write holds text that the project's author chose, and before v0.1.10 `build` and `tools` made a file where such a link led to none, and `types` wrote over whatever was there.
- **Nothing outside the project is read as if it were part of it,** and `fmt` and `fix` change no file that a folder only links to. A link you name yourself, as in `cairn fmt notes.crn`, is followed.
- **What a command started ends with it,** killed or not: the tests, their migrations, a snippet of `cairn mcp`'s, `cairn db`. A program under `cairn run` ends with it too, unless `cairn` is killed outright (`kill -9`), which leaves the program running.

## Programs granted the network and a key

Code mode's programs get neither. This is what `cairn run`, or a host that calls `instantiate`, can rely on when it grants a program `Net` and names a secret ([decision 0100](decisions/0100-a-key-is-used-not-read.md)):

- **A program without `Reveal` can't read a key the host holds.** It has the key's name; the text is put in as a request leaves. Printed, logged, compared, written as JSON or handed to JavaScript, the value is refused or shows as `Secret(***)`.
- **The key goes only to the hosts named for it,** in the header named for it, over `https` (or plain `http` to the same machine, `127.0.0.1` or `localhost`, and nowhere else), and not on to another origin in a redirect.
- **A key for `Std.Crypto` is used for what its host named,** `crypto:hmac`, `crypto:seal` or `crypto:sign`, and for nothing else ([decision 0150](decisions/0150-keys-the-program-cannot-read.md)). A secret that was only named with a host is no key at all, so no tag of it can be had to try passwords against. A program that may use a key can use it on anything: it can sign what it likes and open what it is given, for as long as it runs. It can't take the key away.
- **An answer comes without the key.** Every answer, from any host, is cleared of every key the run's host holds, whether or not the program asks for one ([decision 0111](decisions/0111-every-answer-is-cleared.md)). A model's answer is cleared twice: as it comes, and again once its parts are joined and read. It is cut into pieces by a rule that never looks at whether the text is like the key. No answer says how long it was. From a host named for a key, parts of answers (`Range`) and codings the host can't undo are refused.
- **One program's connections are its own.** Two instances, with different grants, never share one, and a program can't write the headers that say where a request ends or which site it is for.
- **The program reaches only the hosts granted,** redirects included, and no private address unless one is named. On Node, Deno and Bun the address is checked as the connection is made; on an edge worker and in a page, what a name leads to is left to the platform. A name with a dot at its end is the same host as one without, to a grant and to a key.
- **A recording of a test's requests is a run** ([decision 0152](decisions/0152-recorded-web-calls.md)): `cairn test --record` sends them with the real keys, to the hosts a run may reach and no other, and what it writes is cleared as an answer is. Without `--record`, a test with `[Replay]` sends nothing and has a stand-in for each key.

What it can't promise:

- **That a recording holds nothing private.** It has what a service said, and a token that the service handed out is no key that the host knows. The command names where one seems to be, by what its field, its header or its part of an address is called. Read the file before you share it.
- **A service that gives the key back in a form the host doesn't look for.** Taking a key out of an answer is the last line, not the first: three reviews found a way past it, the third in a release. The first line is which hosts a key is named for. The host undoes the escapes of JSON, JavaScript, URLs, pages, Markdown and mail, decodes base64 and hex, one inside another too, and removes the key wherever that shows it. A service that reverses it, splits it over two fields, encrypts it, writes it in other capitals or with something between its characters, gives its bytes as a list of numbers, or puts it in something compressed or packed, gets past that, and so does one that offers its answers in parts by a way of its own (`?from=10&to=20`). Name only hosts you would give the key to. The same service under a name no key is named for is cleared too, but may be asked for a part of an answer, and a part of a key isn't found.
- **A project that isn't yours.** The host of a project is its own `cairn.toml`, so the author of a copied project grants it what they like: any host, and any variable of your environment by name, as a setting, a secret or a model's key. A single file is granted only what you type. Read the manifest first ([SECURITY.md](../SECURITY.md), "Who grants depends on what you run").
- **What a program without the key is shown.** A program is cleared of the keys its own host named. Another one, granted the same service and no key, sees whatever that service shows anyone.
- **What a key can do at its own host.** A program can use it for anything the service allows it. Give a key that can do little.
- **How long the key is.** The pieces a stream arrives in can tell.
- **Guessing by effect.** A program can learn that a key works, and its name; not its text. Looking for a key takes a little longer where text is almost it, and nothing evens that out: a third review could measure it only with a million copies of a guess in one answer.
- **Keys of fewer than eight characters** aren't removed from answers.
- **The host's own JavaScript,** a binding's included, has everything the process has.
- **A key kept as a `string`,** by a program that has it from somewhere else, is protected by none of this.

## An agent

A program that lets a model call its functions ([decision 0125](decisions/0125-an-agent-and-when-it-asks.md)). The adversary is whoever wrote any text the model reads: a page, a ticket, a row. The model is taken to do what that text says.

What holds:

- **A model calls the tools it was given, and nothing else.** Their `uses` is the whole of what it can reach, inside the run's grant.
- **Arguments are read strictly.** A tool never runs with ones that don't fit its parameters.
- **Once text from outside is in the conversation, a tool that could change something isn't run without a yes** from the program's `approve`, which sees the call with the characters that Unicode calls hidden, blank or unassigned written out, but for joiners where a script or an emoji needs one. No `approve` is a no.
- **An agent that a tool runs is held to the same.** It begins with what its caller has read, what it reads counts for its caller, and a yes to the tool isn't a yes to what its helper calls.
- **What counts as that is read from a tool's `uses`,** on the safe side: `Net` both changes and brings. So is what it comes to: a tool that calls one that brings text from outside brings it too, and so does one that gives a top-level value whose text the program fetched or worked out. An author can say otherwise in `[Tool(...)]`, and is then trusted, for that tool and all it calls.
- **Nothing runs what a model picks without saying so.** Whoever does declares `Agent`, and no function type without it can hold such a function, wherever its tools came from. What a tool uses is declared by whoever names it, so `cairn why Net` finds that place and `cairn why Agent` the places where a model picks. The host grants each by name.
- **A conversation doesn't forget that outside text is in,** from one question to the next or when it is saved and opened ([decision 0126](decisions/0126-a-conversation-that-remembers.md)).
- **Each step counts** against the model's limit in calls and tokens, before it is sent.
- **You can try it.** A test marked `[Hostile]` puts a stand-in in the model's place that calls your tools with anything it has read, hundreds of times over, and says what broke your asserts ([chapter 5](../spec/05-ai.md#a-model-that-was-taken-over)). A pass says what was tried. It isn't proof.
- **What was done is written down by the host.** `cairn run --trace` keeps a line for each tool that ran, or was refused, and for what it did ([decision 0133](decisions/0133-traces-and-costs.md)). It can't be in a folder the program was granted, so the program can't write to it, change it or see it, and neither can whoever has talked the model into something.

What isn't claimed:

- **That a tool which only reads tells nobody.** One that takes an address sends that address to its owner. A page can ask the model to read `https://example.net/?q=` with what it knows after it, and no yes is asked for. Grant `Net` for the hosts a tool needs, by name, or have it take an id and not an address.
- **That a saved conversation is safe in a stranger's hands.** Whoever can change its text can change what the model has read, and take out that outside text is in. It belongs in the program's own store, and never in a page.
- **That a person's yes is right.** The rule asks for every such call after the first outside text, and people stop reading what is asked too often. Tags that follow a value to where it is used are to replace it ([decision 0045](decisions/0045-ten-features-from-two-researches.md)); they aren't built.
- **That the first turn is safe where the prompt isn't.** Text a stranger wrote and the program put in the prompt counts only if it says `outside: true`. From `0.2` each question has to say `true` or `false`, so nobody forgets it, but `false` is believed. So does a database's row, only if its tool says so. Text that a tool is given with `with` counts by itself, unless it is written out in the program or the tool says `outside: false`.
- **That a trace tells you why.** It says that `PayClaim` ran, and for which question's answer. It doesn't have the arguments, the prompt or the answer: they are people's words. The host of an address is the one name in it that others may have chosen. And it is a file: whoever can write to it on your machine can change it.
- **That calls made in one turn see each other.** They are judged by what the model had read when it wrote them.
- **What an `extern` does beyond what it declares.** One that says `uses Clock` and writes a file is a tool that only reads. JavaScript a program binds is its author's word, here as in a grant.

## A program with files

A program granted a folder, `Fs.Read(./data)` or `Fs(./out)` ([decision 0132](decisions/0132-files-arguments-and-input.md), [chapter 7](../spec/07-runtime.md#files)). There are three adversaries: whoever wrote the program, whoever chose a name it is given, and another program on the machine that changes the folder while it works.

What holds:

- **Nothing outside the folders granted is read or listed,** whatever the path says, on every system.
- **No link is followed** inside one, and a program has no way to make one. A granted folder that is a link itself may not lead out of the project it is in, out of the folder a `../` comes to, or to a hidden name: a copied project brings both its links and its grants, and what was copied beside it.
- **On Linux and macOS a swap gains nothing.** The host has hold of the folder and not of its name, so one that is replaced by a link between the look and the opening is still the first one, and one above it that is replaced is noticed. Nothing outside is made, changed or taken away.
- **What names itself hidden stays hidden:** `.env`, `.git`, `.ssh` and all others that start with a dot, unless a grant names one.
- **A program can't widen its next run.** A grant to write that holds `cairn.toml`, the program, its sources, tests or migrations, its packages, its `[modules]`, or the JavaScript it is handed and what that imports by a path written out in it, is refused at the start, before that JavaScript runs. So it is for a built program and a script, wherever a `cairn.toml` above says there is a project. No program writes a `cairn.toml` anywhere, or a `package.json` where it starts, so a visitor's file can't make a project of a server's uploads.
- **A grant to write may name `evals` or `recordings`.** They are data, not code, so nothing refuses it; but what is there decides whether the next `cairn test` or `cairn eval` passes. Grant neither to a program whose tests you rely on.
- **The database is `Std.Db`'s alone,** with the log beside it, known by what file it is and not only by its name, whether or not the program that asks has a database. So is every copy of it there, made or half made by `cairn db migrate` and `cairn db backup`: each holds everybody's rows, as the database does. A copy anywhere else is a file like any other, so keep it out of every folder a program is granted. For a built program with no `cairn.toml` above it, its host has to say where the database is (`--database`).
- **Nothing the program is handed is an option.** What follows `--` is words, even `--grant`. One exception isn't ours to mend: Bun takes a `--` that comes first for its own, so on Bun put an option before it or write it twice.
- **Whoever leaves early leaves nothing open.** A file being read is closed when its reader goes, even while the host is still opening it, and a change that was given up on isn't begun later. One the system was already making may still finish.
- **An agent that has read a file, or the input, has read text from outside,** and asks before it changes anything ([above](#an-agent)).
- **A model's program in code mode has no files and no input.** Give it a tool that reads one.

What isn't claimed:

- **That on Windows nothing is made outside.** There the host compares what it opened with what the path names, five times over, before it reads or writes a byte: whether a link is on the way and whether it is the same file are two questions, and a folder swapped between them, and back, answers each as it should be. To be fooled every time it would have to be swapped ten times, each at its moment, which no test has seen and nothing rules out. Another program that swaps folders at that very moment could have an empty file or folder made elsewhere, or a file taken away there. An empty file was made about once in six thousand tries on GitHub's Windows machine; the same way of working, forced on Linux, did it a few dozen times. A system with no `/proc`, a Deno that isn't let read it, and an exFAT or FAT disk on a Mac are held the same way, with one thing more: a program that watches a save there, and swaps the folder that the save has just made for itself, under a name nobody can guess, could have what is saved put elsewhere.
- **A project inside a granted folder.** Only those above are looked for. A program granted a folder that holds whole projects may read their databases and change their sources: grant one that holds only data.
- **A file with two names.** A hard link is the file itself, and a disk mounted inside a granted folder is part of it. Neither is looked for.
- **What another program does to the same files.** Two that write one file take turns at whole files, and the last one wins. Nothing locks.
- **That a program can't fill the disk,** a file of 64 MB at a time. A test may write 256 MB. A save cut short by a crash or a killed process leaves a `.cairn-….partial` file, which no program sees.
- **What a file says.** It is text somebody wrote. A program that follows an instruction in one is caught only where that needs something it wasn't granted.
- **JavaScript that the program binds.** One that says `uses Fs` reads what it likes, as in v0.1, and a folder's grant lets it run. Only `Std.Fs` is held to the folder. What that JavaScript imports without a path, through `package.json`, or by one it puts together as it runs, isn't known to be the program's either. The host looks for paths written out in it, and is no reader of JavaScript: grant a folder that holds only data. Nor is what a host hands over from its own code, unless the host lists it (`files.program`).
- **Who may read what a program writes.** A new file has the permissions the system gives one. A file written over keeps its mode, and loses an access list.

## A program with packages

What a package may do is its line in `cairn.toml` ([chapter 3](../spec/03-permissions.md#packages)), and how it arrives is [chapter 6](../spec/06-modules-and-packages.md#packages-from-the-registry). The adversary is whoever wrote the package, or whoever took over their account.

- **A package does nothing that its line doesn't allow,** in the program that uses it: not when it is compiled, not through a task, a stream, an interface or a function that it hands you, and not through another package. A name in the line (a host, a setting, a model, a folder) holds it while the program runs.
- **Nothing of a package runs when it is fetched, checked or built.** Its tests and evals run only where its folder is named, `cairn test packages/slugs`, and then with what its own `cairn.toml` grants them. So don't name the folder of one you haven't read.
- **A package that was fetched is the one the lock names,** to the byte, whenever the project is read. Someone who can change both `cairn.lock` and the files can change your sources too.
- **A new version that asks for more is refused,** and one from this week isn't taken, unless you name what you want.
- **What a package says is text from outside:** its doc comments, its names, its messages. `cairn init --agent` puts only its name, its version and its line into an agent's notes.

What isn't claimed:

- **That a package does what its name says.** One that may do nothing can still loop for ever, stop the program, print, or give a wrong answer.
- **That an update is good because it asks for nothing new.** One that may reach a host can send that host something else tomorrow.
- **JavaScript.** What `modules` allows can do whatever the host can.
- **What you hand it.** A function of yours that a package calls does what you may do.

## A program with a database

What `Std.Db` holds a program to is in [chapter 8](../spec/08-databases.md#permissions) and [decision 0113](decisions/0113-sqlite-first-and-smaller.md). The adversary is whoever sends the program its values, a model included, and the program itself where its grant is `Db.Read`.

What holds:

- **A value is never SQL.** A statement's text is written in the program and fixed when it is compiled; every value is bound. A list is bound as one value too.
- **No statement but the program's.** The module calls each by its number. The host prepares them all when it opens the database, and takes no SQL after that.
- **`Db.Read` reads.** The file is opened for reading only, and SQLite's authorizer refuses everything but reading, whatever the module says of its own statements.
- **One file.** It is the one the project or the command names, inside the project's folder, links followed. A journal beside it that names another file isn't handed to SQLite, which could delete that file.
- **No program changes the tables.** Migrations are applied by `cairn db migrate --apply`, which a person types: all of them or none, after a copy is made. Without `--apply` it lists the tables whose rows they would delete or write over.
- **Nothing acts behind a statement.** A database with a trigger in it isn't opened. Tables that another tool added can't be named by any program ([decision 0121](decisions/0121-what-the-database-keeps-of-its-tables.md)).
- **A statement ends.** On Node each runs in a process apart from the program, which is ended when the statement has run for 10 seconds (or what `cairn.toml` says), when it has made that process grow by 512 MB, when its task is cancelled, and when the program is gone. Nothing it did is saved. It sorts in memory and not in a temporary file. The process has an empty environment ([decision 0123](decisions/0123-a-statement-can-be-stopped.md)).
- **A model's program in code mode has no database.** Give it a tool that asks one.

- **Whose rows, where a migration says so.** A statement on a table with an owner says whose rows it means with a value that only one file can make, or it doesn't compile. What a foreign key would do to other rows counts as the statement's. A model that runs a tool can't choose it, since the program gives it and the model isn't told ([decision 0128](decisions/0128-what-a-tool-is-given-by-the-program.md), [0129](decisions/0129-tables-with-an-owner.md)). Every function that reaches everybody's declares `EveryOwner`, and a run has to grant it.

What isn't claimed:

- **That slow questions can't hold up the rest.** Four statements run at once, so four slow ones hold up everybody else until they are stopped, and those who waited for 5 seconds are told `Busy`. Index what strangers can ask by, put a `limit` on what they can list, and choose a lower limit if they can start the slow ones. Someone who starts one and goes away doesn't stop it. A transaction counts too, for as long as it is open, and no limit ends one that waits for something else.
- **What a `WithTimeout` on a write means.** Its time can be up while the write is being saved, and then it is saved. Only the database's own `TimedOut` says that nothing was.
- **That a program can't fill the disk.** What it saves stays, one save at a time. A single statement that writes for its 10 seconds takes what it can beside the file, and the next save after it is stopped gives all but 16 MB of that back.
- **Any limit on time in `cairn test`, or on Deno and Bun,** where a statement runs in the program's own process.
- **Which rows, in a table that no migration gives an owner.** `Db.Read` reads every table, and who may see which row is the program's to check. In one that has an owner, it is still the program's to see to that the `Customer` it holds is whoever is asking. A key can tell too: an `insert` refused as `Duplicate` says that somebody has that one, and a `delete` refused as `BrokenReference` that some row refers to this one.
- **Anything against somebody who can write the file.** It isn't encrypted or signed, and neither are the copies that `migrate` leaves beside it. They hold everything the database does, so keep them as carefully and out of git. A new database can be read by whoever your system lets read a new file, which on most is everyone with an account; a copy is as private as its original.

## A program that serves

What `Http.Serve` holds a request to is in [chapter 7](../spec/07-runtime.md) and [the guide to deploying](deploying.md). One thing it expects of whoever runs it:

- **A proxy in front that reads whole bodies, if strangers can reach the server.** The server limits a body's size, the time a request may take to arrive, and the bytes all the bodies still arriving may hold between them. It doesn't know one caller from another, so somebody who sends many bodies slowly can take all that room, and everyone else who sends a body is told to come back (`503`). A proxy that waits for the whole body, and limits how many each caller sends, is what stops that. The server listens on its own machine only, so a proxy is there already in any deployment.

A program that offers its tools to agents ([decision 0127](decisions/0127-a-programs-tools-for-other-agents.md)) is one of these, and five more things are up to it:

- **Who may call.** `Mcp.Answer` runs any tool in its list for whoever sent the message. The program checks who that is before it answers. Over input and output it is whoever started the program, and `Mcp.OverStdio(request)` says so; no request over HTTP can.
- **What the calling model has read.** Nobody here can see it, so nothing is asked before a tool that changes something. Offer strangers' agents only what may be done by anyone who can call.
- **What a tool's error says.** It goes to the caller as it is written.
- **How long a tool takes.** The server runs 256 requests at once and lets as many wait. A caller who fills them with calls of a slow tool leaves no room for anybody else, and a small request is enough for each. Limit what one caller may have under way, in the proxy or in the program, and give a slow tool a limit of its own with `WithTimeout`.
- **What JavaScript it binds does with the output,** where an agent speaks over it. What JavaScript prints is kept out of the messages. JavaScript that writes to descriptor 1 itself, or starts a program that does, can put a message of its own among them, and JavaScript that reads descriptor 0 can take some. What it writes to the error output isn't marked, so it can look like a line of the log, as it can wherever the program runs.

## How it has been tested

- **Milestone 1's first review** (20 December 2026): three fresh agents, on the compiler's half, the runner and the benchmark. Eight Highs, among them calls inside an enum's methods that reach didn't find, so the runner didn't pin them, and four ways to fool the benchmark's judges. All fixed, with tests.
- **The second review** (21 December 2026): one fresh agent, 72 tool calls, on the fixes. Two Highs (the Python and TypeScript judges could still be fooled), three Mediums, among them a grant of `Tool` that refused every call of a program saying `uses Tool;`, a regression of the per-call check, and three Lows. All fixed, with tests.
- **The third review** (21 December 2026): one fresh agent, 65 tool calls. Five Highs, all ways past the benchmark's judges, each through a gap between a reader of the text and the language itself (a `:=` in a comprehension, `typing.get_type_hints`, a replaced `console.log`, `if (1) /'/` read as a division, a `//` inside an interpolation), and one Medium: variation selectors weren't refused. Fixed by making the judges hold without their readers: a Cairn answer is judged by what its build imports and its `uses` by the compiler's reach report, a TypeScript answer runs in a realm of its own with no host globals, and the Python stand-ins' logs are kept by the host, outside Monty, where nothing can take from them.
- **The fourth review** (21 December 2026): one fresh agent, 53 tool calls, on the new structures themselves. Two Highs: a TypeScript answer that declared `function* JSON` had the bridge between the realms hide the main realm's own `JSON` from the tests, and a Python answer that ran a stand-in's `__init__` again pointed it at an empty log. One Medium, a rule of the third review's fixes that refused two fair stored answers. All fixed.
- **Milestone 2's review** (22 December 2026): one fresh agent, on what people will run. Two Highs: a program could have a person shown one set of arguments and another sent, by naming a property twice inside an argument that takes JSON, or with a whole number past 2^53; and the quick start, followed after a failed install, led to a stranger's npm package. Five Mediums, among them two questions at once hanging the example, and a replay that gave two tasks' answers in another order. All fixed, with tests.
- **Its fixes' review** (22 December 2026): one more fresh agent, on those fixes and the ones three newcomers asked for. One High: a host too busy to end a run on time could make a call that was still waiting, after it had been given a result that said nothing of it. Nothing is called, asked or added to a result once a run is over ([decision 0099](decisions/0099-what-a-call-that-failed-tells.md)).
- **The attacks are kept:** 56 programs from the four reviews (three of them fair answers that a judge once refused or might) and four more that only the run-time holds stop, in `bench/models/codemode/attacks/`, each run by `scripts/test-bench-models.mjs` and held to the outcome it had when its hole was fixed. The runner's own tests (`scripts/test-codemode.mjs`) hold every refusal, outcome and limit, and that a call the reach report missed is still refused.
- **The fuzzer** changes every program in the repository thousands of times on each push, holding the compiler to building every program it accepts.
- **The judges again:** after each review, every stored answer was judged again with the new judges. The last time, after the fourth review's fixes, that was 480 first answers from every run, and none changed outcome; the third review's fixes had changed two, which the fourth review caught.
