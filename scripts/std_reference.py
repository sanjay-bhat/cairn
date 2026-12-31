#!/usr/bin/env python3
"""Writes docs/standard-library.md: every public type and member of the standard library's
namespaces, with what its source says of it. Read from crates/cairn-compiler/src/std/, so the
page can't promise what the compiler doesn't have.

    python3 scripts/std_reference.py          writes the page
    python3 scripts/std_reference.py --check  fails if it isn't current
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STD = os.path.join(ROOT, "crates/cairn-compiler/src/std")
PAGE = os.path.join(ROOT, "docs/standard-library.md")

# In the order someone new needs them. What `using` opens, the file, and one line on it.
NAMESPACES = [
    ("Std.Http", "http.crn", "Requests out, and serving. Sending needs `Net`, serving `Serve`."),
    ("Std.Env", "env.crn", "The settings and secrets the host names. Needs `Env`."),
    (None, "secret.crn", "`Secret<T>`, which every program sees without a `using`."),
    ("Std.Ai", "ai.crn", "Questions to a language model. Needs `Llm`."),
    ("Std.Agents", "agents.crn", "A model that calls the program's own functions. Needs `Llm`, `Agent` and what those use."),
    ("Std.Mcp", "mcp.crn", "The program's own tools, offered to other people's agents. Needs `Agent` and what those use."),
    ("Std.Db", "db.crn", "The project's database, its SQL checked when compiling. Needs `Db`."),
    ("Std.Fs", "fs.crn", "Files in the folders the host names. Reading needs `Fs.Read`, changing `Fs.Write`."),
    ("Std.Evals", "evals.crn", "The rows an `eval` runs over and the scores it gives. A file with an `eval` sees it without a `using`, and no other can use it. Asking a judge needs `Llm`."),
    ("Std.Json", "json.crn", "Values as JSON and back."),
    ("Std.Time", "time.crn", "The time, waiting and timeouts. Most of it needs `Clock`."),
    ("Std.Random", "random.crn", "Numbers and choices from the host's generator. Needs `Random`."),
    ("Std.Crypto", "crypto.crn", "Hashes, comparing secrets, checking signatures, and keys that sign and seal."),
    ("Std.Encoding", "encoding.crn", "Bytes as text: hex and base64."),
    ("Std.Dom", "dom.crn", "The page a program runs in. Needs `Dom`."),
    ("Std.Tools", "tools.crn", "What the files `cairn tools` writes are built on; few programs need it by name."),
    (None, "tool_error.crn", "`ToolError`, which every program sees without a `using`."),
]


def signature(lines, i):
    """The declaration that starts at line `i`, without its body: up to a `{` or a `=>` at the
    end of its brackets, on one line."""
    depth, out = 0, ""
    for line in lines[i:]:
        text = line.strip()
        for k, c in enumerate(text):
            if c in "([":
                depth += 1
            elif c in ")]":
                depth -= 1
            elif depth == 0 and (c == "{" or c == ";" or text.startswith("=>", k)):
                return (out + " " + text[:k]).strip()
        out = (out + " " + text).strip()
    raise SystemExit(f"std_reference.py: no end to: {lines[i]}")


def declarations(name):
    """Each public declaration of a file: how deep it is, its signature, its comment, and, of
    an enum, its cases as written."""
    with open(os.path.join(STD, name), encoding="utf-8") as f:
        lines = f.read().split("\n")
    found, doc = [], []
    for i, line in enumerate(lines):
        text = line.strip()
        if text.startswith("///"):
            doc.append(text[3:].strip())
            continue
        if text.startswith("["):
            continue
        if text.startswith("public "):
            depth = (len(line) - len(line.lstrip())) // 4
            sig = signature(lines, i)[len("public "):]
            cases = []
            if re.match(r"enum\b", sig):
                for inner in lines[i + 1:]:
                    if inner == "}":
                        break
                    if inner.strip().startswith("public "):
                        break
                    cases.append(inner[4:] if inner.startswith("    ") else inner)
            # What an opaque record is made of is its own business.
            if sig.startswith("opaque record"):
                sig = re.sub(r"\(.*\)$", "", sig)
            found.append((depth, sig, " ".join(d for d in doc if d), "\n".join(cases).rstrip()))
        doc = []
    return found


def page():
    # `console.crn` has nothing public: it is `Console`'s, in the built-in types.
    unlisted = set(os.listdir(STD)) - {name for _, name, _ in NAMESPACES} - {"console.crn"}
    if unlisted:
        sys.exit(f"std_reference.py: NAMESPACES has no line for {', '.join(sorted(unlisted))}")
    out = [
        "# The standard library",
        "",
        "Every public type and member of the standard library's namespaces, written by `scripts/std_reference.py` from the library's own source; don't edit it. What a program sees without them (`string`, `List`, `Map`, `Option`, `Result`, `Console`, `Log`, `Assert`) is in [the built-in types](stdlib.md), member by member; [the language in one page](language.md) shows them at work.",
        "",
        "`using Std.Http;` opens a namespace. A member that says `uses Net` needs that capability, declared by the program and granted by whoever runs it ([permissions](../spec/03-permissions.md)). A record's fields are part of its signature; what an `opaque` one holds isn't shown. [Your own program](your-own-program.md) uses some of it, start to end.",
        "",
        "What a program is started with needs no namespace: `args` is what follows `--`, and `Console.ReadLine()` and `Console.ReadAll()` read what is piped in, with `Stdin` ([your own program](your-own-program.md#files-arguments-and-what-is-piped-in)).",
        "",
    ]
    for path, name, what in NAMESPACES:
        out += [f"## {path}" if path else f"## {re.match(r'`(\w+)', what).group(1)}", "", what, ""]
        for depth, sig, doc, cases in declarations(name):
            if depth == 0:
                title = re.search(r"(?:record|class|enum|interface|extend) ([\w<>, ]+)", sig)
                out += [f"### {title.group(1).strip()}".replace("<", "\\<") if title else f"### {sig}", ""]
                if doc:
                    out += [doc, ""]
                if cases:
                    out += ["```text", sig + " {", *("    " + c if c else c for c in cases.split("\n")), "}", "```", ""]
                elif "(" in sig:
                    out += ["```text", sig, "```", ""]
            else:
                out.append(f"- `{sig}`" + (f": {doc}" if doc else ""))
        if out[-1] != "":
            out.append("")
    # Two members' lists, a blank line apart from what follows them.
    text = "\n".join(out).rstrip() + "\n"
    return re.sub(r"(\n- [^\n]*)\n(#+ )", r"\1\n\n\2", text)


if __name__ == "__main__":
    made = page()
    if "--check" in sys.argv[1:]:
        with open(PAGE, encoding="utf-8") as f:
            if f.read() != made:
                sys.exit("docs/standard-library.md isn't what the library's source says: run python3 scripts/std_reference.py")
        print("ok: docs/standard-library.md is what the standard library's source says")
    else:
        with open(PAGE, "w", encoding="utf-8") as f:
            f.write(made)
        print(f"wrote docs/standard-library.md ({made.count(chr(10))} lines)")
