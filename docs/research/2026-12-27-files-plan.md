# Build plan for files, arguments and input: Phase 7's first milestone

27 December 2026. A proposal, which the maintainer accepted the same day: decision 0132 records it. Where building it showed something else, the record says so and this doesn't.

## 1. What a program would look like

```cairn
using Std.Fs;

uses Fs.Read, Stdin;

// cairn run count.crn -- notes.txt
foreach (path in args) {
    let text = (await Fs.ReadText(path))?;
    Console.Print($"{text.Split("\n").Count} {path}");
}
```

```text
cairn run --grant "Fs.Read(./notes)" count.crn -- notes/today.txt
```

| Call | Gives | Uses |
|---|---|---|
| `Fs.ReadText(path)`, `Fs.ReadBytes(path)` | The whole file, up to 64 MiB | `Fs.Read` |
| `Fs.Lines(path)` | A `Stream` of its lines, for a file of any size | `Fs.Read` |
| `Fs.List(folder)`, `Fs.Info(path)` | What is in a folder; a file's size and when it changed, or `None` | `Fs.Read` |
| `Fs.WriteText(path, text)`, `Fs.WriteBytes(path, bytes)` | The whole file in place of what was there | `Fs.Write` |
| `Fs.AppendText(path, text)` | Added at its end | `Fs.Write` |
| `Fs.MakeFolder(path)`, `Fs.Delete(path)` | One folder and those above it; one file or an empty folder | `Fs.Write` |
| `Fs.In("pages")` | A `Folder` with the same calls, which reach nothing outside it | as each call |
| `Console.ReadLine()`, `Console.ReadAll()` | A line of the input, or `None` at its end; all of it | `Stdin` |

Each gives a `Result`, with `FsError`: `NotFound`, `Exists`, `Refused(why)`, `NotText`, `TooLarge(limit)`, `Failed(why)`. Text is UTF-8, and a file that isn't is `NotText`, never text with holes in it.

`Fs` is `Fs.Read` and `Fs.Write` together, as `Db` is.

## 2. What is granted

**A folder, always by name:** `Fs.Read(./data)`, `Fs(./out)`. `Fs` alone isn't a grant, as `Env` alone isn't. A path in a grant starts from the project's folder, or from where the command is run for a program that is one file, and so does a path in the program. Whoever runs it may grant a folder anywhere; the program reaches it by the same path.

**What a grant to write may not hold:** the project's `cairn.toml`, `package.json` or `node_modules`, its programs, its migrations, its database's file, or a `.git`. A program that could change those could change what the next run is granted, or run whatever it likes. Such a grant is refused at start, and the message says to name a folder that holds data only.

## 3. Holding a program to its folder

The usual way is to work out where a path leads, see that it is inside, and open it. Go's authors describe what is wrong with it: between the look and the open, a folder can be swapped for a link [1]. Node's own permission model was got around with chains of folders and links, CVE-2025-55130 [2]. And Go calls its own answer weaker when it runs on Node, which has no call to open a file relative to an open folder [1]. The table below is how to do without that call.

**The rule: no link inside a granted folder is followed.** Not one that stays inside, either, which Go's does follow: a rule with no exception is one the system can be asked for. The granted folder itself may be a link, and is worked out once, at start.

| Host | How the system is asked | Tried? |
|---|---|---|
| macOS | Opened with `O_NOFOLLOW_ANY`, which refuses a link anywhere in the path. Node hands the flag on | Yes, Node 24.20: a file behind a linked folder was refused. `O_NOFOLLOW`, which is the flag usually named, read it. (It holds for opening. A file taken away, or a folder made, still went through the link: the folder has to be named by what is open, `/.vol/<disk>/<number>`) |
| Linux | Each folder on the way opened in turn through `/proc/self/fd/<the last>`, with `O_NOFOLLOW`. The kernel's `openat2` does it in one call, and Node has no way to make it | **No.** To be tried on GitHub first of all |
| Windows | Opened, then looked at: the open file has to be the one the path names, inside the folder, before a byte is read or written | **No.** It leaves a moment in which another program could have an empty file made elsewhere |

What the program itself can do doesn't widen that: it can't make a link, on any of them.

## 4. What an attacker would try

Each is a test before it is a feature.

| # | The attempt | What stops it |
|---|---|---|
| 1 | `../../etc/passwd`, `/etc/passwd`, `C:\`, `\\server\share` | The path is worked out on paper first, and has to be under a granted folder |
| 2 | A link to a file, or to a folder, in the granted folder | Never followed |
| 3 | A folder swapped for a link while the program runs, over and over | The same, asked of the system in the open itself |
| 4 | A pipe or a device, which would hold the program up for ever | Opened without waiting, then only a plain file is read |
| 5 | `.env`, `.git/config`, `.npmrc`, `.ssh` in the granted folder | A name that starts with a dot isn't reached unless the grant names it, and isn't listed |
| 6 | On Windows: `NUL`, `COM1`, `a.txt:hidden`, `a.txt.`, `ENV~1` | Refused by their spelling |
| 7 | A zero character in a path | Refused |
| 8 | Changing `cairn.toml`, or a program, for the next run | Such a folder can't be granted to write (section 2) |
| 9 | The database's file, around `Std.Db`'s checks | The same; a grant to read it is refused as well |
| 10 | A file of 40 GB, or a line with no end | 64 MiB for a whole file, 1 MiB for a line, as for a web answer |
| 11 | A visitor's name for a page, `pages/../accounts.csv` | `Fs.In("pages")`: only what is under it |
| 12 | A save that is stopped half way | Written beside its place, then given its name. It costs nothing: 0.76 ms for 1 MB, and 0.93 in place |
| 13 | A file whose text tells an agent what to do | A tool that reads files brings text from outside (decision 0125), so changes ask first |
| 14 | A program from a model, in code mode | It is granted tools and nothing else, as today |

**Not stopped, and said so:** a hard link, which is another name for the same file. Whoever can make one in the folder could mostly have read the file. Nor a disk mounted inside the folder.

## 5. Arguments

`args`, a `List<string>`, in the entry file's statements, as in C#. `Main` may take it: `Main(List<string> args)`. They come after `--`. They are values handed to the program as it starts, so nothing is granted or declared: whoever typed them gave them. A program that has its own `args` keeps it.

**Not chosen:** `Env.Args()`. It would be under `Env`, which is granted by name, and arguments have none.

## 6. Input

Reading what is piped in is `uses Stdin`, and is granted: `--grant Stdin`. Printing needs no permission because nothing comes back; this does, and somebody else wrote it. It is refused with `--listen stdio`, where the input is an agent's messages.

## 7. Where it runs

Node first. Deno and Bun once their tests pass; neither has been tried. In a browser and on an edge worker, a program that uses them is refused at start.

In a test, each has an empty folder of its own, with a copy of the project's `tests/files/` in it, and nothing outside is touched.

## 8. Size

The loader's part is a region left out of a program that uses no files, so no program that has none grows, a conversation with 36 bytes left included.

## 9. In order

1. Linux and Windows, tried on GitHub: whether section 3 holds. If it doesn't on one of them, this comes back with what does.
2. Grants: `Fs.Read(./data)` in the command, the manifest and the loader.
3. Reading, with attacks 1 to 7, 9 and 10.
4. Writing, with 8, 11 and 12.
5. `args`, then `Stdin`.
6. Tests' folders, tools, the guide, and `apps/films` reading its films from a file.
7. A security review by an agent that has seen none of this, told to get out of the folder.

## Sources

1. Go's blog, "Traversal-resistant file APIs": https://go.dev/blog/osroot
2. https://nvd.nist.gov/vuln/detail/CVE-2025-55130
