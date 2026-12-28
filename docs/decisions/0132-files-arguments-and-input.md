# 0132: files by folder, what a program is handed, and its input

- Status: accepted (v0)
- Date: 2026-12-27

## Context

A Cairn program could ask a model, keep a database and serve the web, and couldn't open a text file. It had no way to be told which file, either: no arguments, and nothing to read what is piped into it. Decision [0131](0131-phase-7-plan.md) puts all three first in Phase 7, because the application that phase builds begins with a file of films.

`Fs` was a capability already, with nothing behind it. Granted as it stood, it would have been the whole disk, which is what most languages give and what nobody means.

A folder is harder to hold a program to than it looks. The usual way is to work out where a path leads, see that it is inside, and open it. Between the two, another program can put a link where a folder was. Go and Node have each published how that got round them, and [the plan](../research/2026-12-27-files-plan.md) has the sources.

## Options

**For what is granted.** The whole of `Fs`, a list of files, or a folder by name. The first says nothing. The second is out of date as soon as a program makes a file. The folder is what a person can judge: "it may read `data`". Chosen.

**For links.** Follow those that stay inside, as Go's `os.Root` does, or none. The first needs the program to work out where each leads, and that is the moment an attack lives in. "None" is a rule the system itself can be asked to keep. Chosen.

**For arguments.** `Env.Args()`, a parameter of `Main`, or `args` as in C#. `Env` is granted by name, and arguments have none. `args` is what a C# programmer, and a model, writes first. Chosen, with the parameter beside it.

**For the input.** Free, as printing is, or granted. What is printed is the program's own. What is read was written by somebody else, and in an agent's server it is the agent's messages. Granted.

## Decision

```cairn
using Std.Fs;

uses Fs.Read;

// cairn run --grant "Fs.Read(./notes)" count.crn -- notes/today.txt
foreach (path in args) {
    let text = (await Fs.ReadText(path))?;
    Console.Print($"{text.Split("\n").Count} {path}");
}
```

### Files

1. **`Std.Fs` reads, lists, writes, adds to and takes away files,** each call a `Result` with `FsError`. `Fs.Lines` gives a file of any size a line at a time. Text is UTF-8, and a file that isn't is `NotText`, never text with holes in it. A save takes the old file's place whole.
2. **`Fs` is `Fs.Read` and `Fs.Write` together,** as `Db` is of its two.
3. **A grant names a folder:** `Fs.Read(./data)`, `Fs(./out)`, on the command line and in `cairn.toml`. A path starts at the project's folder, or where the command is run for a program that is one file. The host that starts a built program says the same: `instantiate({ grant: ["Fs(./data)"], files: { folder } })`. Plain `Fs` still grants what it did in v0.1, the binding of a program's own JavaScript that says `uses Fs`. It names no folder, so a program that uses `Std.Fs` is refused with it.
4. **No link inside a granted folder is followed,** not even one that stays inside. The granted folder itself may be a link, and where it leads is settled once, before the program runs. It may not lead out of the project it is in, out of the folder paths start from, or, for `../shared`, out of the folder its dots come to: a copied project brings its links and its grants with it, and whoever runs it reads `./data`. Nor may it lead to a name that starts with a dot which the grant doesn't have.
5. **A name that starts with a dot isn't reached or listed** unless the grant names it: `Fs.Read(./data/.cache)`. One with an unseen character before the dot counts, since two kinds of disk pass over those. That is where settings, keys and a repository's history are kept.
6. **A grant to write may not hold what decides the next run:** `cairn.toml`, `package.json` and its lock, `node_modules`, `.git`, a project's `src`, `tests`, `db` and `AGENTS.md`, the files under its `[modules]`, the program itself, or the JavaScript it is handed with what that imports by a path, there already or not. It is refused at start, before any of that JavaScript runs, and says to name a folder that holds only data. A project is any folder with a `cairn.toml`, above the granted one, above where paths start or above the program's own file, so this holds for a built program and for a script too. No program writes a `cairn.toml` in any folder, since that would make a project of it, or a `package.json` and its like in the one it starts in. The database that project names is refused to a reader as well, under any name and whether or not the program has a database: only `Std.Db` opens it.
7. **`Fs.In("pages")` is a folder of the program's own making,** with the same calls, which no name given to it leads out of. It is for a name somebody else chose, and it grants nothing.
8. **What is given up on stops there.** A file is closed when its reader leaves, whenever that is, and a save, an addition or a removal that hasn't begun yet doesn't. One the system already has may still finish, since nothing calls it back.
9. **In a test, each has a folder of its own,** with a copy of the project's `tests/files` in it, and needs no grant. Nothing outside is touched.

### What the program is handed

10. **`args` is a `List<string>`: what follows `--`.** It is as if the entry file began with `let args: List<string> = ...;`, so its functions and tests see it, and no other file does. Nothing is declared or granted: whoever typed them gave them. A program that has something of its own called `args` keeps it. `Main` may take the list instead: `void Main(List<string> args)`.
11. **Nothing after `--` is ever read as an option,** by `cairn run` or by a built program, whether or not it reads `args`. A script that hands on somebody's text after `--` must not be handing them `--grant`.

### Input

12. **`Console.ReadLine()` gives the next line or `None` at the end, and `Console.ReadAll()` the rest,** with a capability of their own, `Stdin`. It is read only when asked for, and a line that is given up on stays for the next to ask. Bytes that aren't UTF-8 become `U+FFFD`, since what is typed or piped can't be opened again as something else. At most 64 MB is held at once.
13. **It is refused with `--listen stdio`,** where the input is an agent's messages. A host may give a text in its place, and has to where there is no input, as in a browser.

## Why

- **The folder is named by what is open, not by its path.** On Linux each folder on the way is opened in turn through `/proc/self/fd`, refusing links. On macOS the open refuses a link anywhere in the path (`O_NOFOLLOW_ANY`), and the folder then goes by its number on the disk. Nothing put in its place afterwards is what the program has hold of.
- **A program can't widen that itself.** It has no way to make a link, on any system.
- **A model's program is the case to design for.** It is granted a folder by a person who hasn't read it. What it can do is then a sentence: read these, change those.
- **Reading a file, or the input, brings in text from outside.** A tool that `uses Fs.Read` or `Stdin` counts as bringing it ([0125](0125-an-agent-and-when-it-asks.md)), so an agent that has read one asks before it changes anything.

## How we know

`scripts/test-files.mjs` is the plan's list of attacks as sixteen tests of the real code, the first review's as eight more, the second's as six, the third's and Windows's as five, and what GitHub's code scan found as one: a path of many dots, whose refusal took 1.6 times as long for each dot more. Another process swaps a folder for a link as fast as it can while the program reads, writes, makes and takes away. The same loop runs a version that looks first and opens afterwards, to show that the attack works at all: on GitHub's Linux machine that version was fooled 456 times, and this one never read, listed or changed anything outside. `--defences` takes each of 91 defences out in turn, and a test fails for each. `crates/cairn/tests/files.rs` tries whole projects, by the command and as built programs.

Two of the design's sentences were wrong, and only trying them showed it. On macOS, refusing links holds for opening a file, and not for taking one away or making a folder, which went through the link: hence the number. And on Windows there is no such call at all.

An independent reviewer then attacked the finished work. The opening of files held. What was around it didn't: which file is the database was known only to a program that used it, `migrations` was the wrong name for `db`, a link in a copied project led to `~/.ssh`, and on Linux a folder above the granted one could be swapped. A second one attacked the mending, and again got nothing from outside a folder. But a visitor who left a server while it opened a file left the file open, and 2,000 of them left 2,000; one who named an upload `cairn.toml` kept the server from starting again; and the JavaScript a program is handed was read for its imports too simply, and run before the grants were judged. A third looked only at that second mending, and found neighbours it had missed: a copied project that wrote `../../bundle/all` for its own folder `Bundle` read what was around it, an upload called `package.json` did what `cairn.toml` had, and an addition was still made after its time ran out. The points above are as they stand after all three.

`tests/host/notes.crn` is one program run some thirty ways by both commands and as a built program, with files, words and an input.

## Consequences

- **What the compiler says to somebody else's habit** (`File.ReadAllText`, `readFileSync`, `process.argv`, `sys.argv`, `input()`, `Console.ReadKey`) names Cairn's own way. It used to give a few lines of JavaScript to write, or nothing.
- **On Windows, a moment is left.** What was opened is compared with what the path names before a byte is read or written, so nothing outside is read, listed or overwritten. Another program that swaps folders at that very moment could have an empty file or folder made elsewhere, or a file taken away there. It didn't happen in the test on GitHub's Windows machine. It did on Linux when made to work the same way: 44 empty files, 26 files taken away and 48 folders, over thousands of tries. A system with no `/proc`, a Deno that isn't let read it, and an exFAT or FAT disk on a Mac are held the same way.
- **A hard link isn't seen,** since it is the file under another name, nor a disk mounted inside the folder. Whoever can make either could mostly have read the file.
- **A project inside a granted folder isn't looked for,** only those above. A folder of whole projects is no folder of data.
- **A script that a handed file only names is held too,** when it is named by a path: `new Worker("./out/films.js")` keeps `./out` from being granted to write.
- **A module that JavaScript finds without a path isn't seen:** through `imports` in `package.json`, a workspace, or an address made as it runs.
- **A folder with a comma in its name can't be granted,** since a comma ends a grant.
- **A copied project's links stop working** where a program reaches through one. The message says so.
- **A built program no longer reads an option after `--`,** which it did, by accident. And a program that reads `args` refuses a stray word before the `--`, so that a forgotten `--` is an error and not a word left out. Bun takes a `--` that comes first for its own, so there it is written twice: `bun count.mjs -- -- notes.txt`.
- **A server's handler may read `args`, and may not change it,** since every request would see the change (C0295).
- **Every program's loader grew by the lines that stop at `--`.** A conversation with a model, the largest thing held to 160 KB, went over by 46 bytes, and is 4 KB under since a program without streams or groups of tasks no longer carries the code for them. The rest is left out of a program that doesn't use it.
- **`FsError` may gain a case in `0.1.x`,** as the library's other errors may.

## Left out

- **Watching a folder, permissions of files, moving one, and links:** none is needed by the application. `Fs.Move` is the likeliest to come.
- **Writing a file a piece at a time.** `AppendText` adds to one, and a write holds 64 MB.
- **A library that reads options out of `args`.** Matching on the list does for a few.
