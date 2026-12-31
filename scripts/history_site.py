"""The History section of the website (/history/), built by scripts/build-site.py.

Everything on these pages is made from files in the repository, so the pages can't say
something the record doesn't:

- the expert and newcomer histories are docs/history/expert.md and newbie.md, drawn as
  HTML and also copied as Markdown for coding agents;
- the story is docs/history/story.json: chapters of panels, each naming the decision
  records, commits and pull requests it is drawn from. A panel whose source doesn't exist
  stops the build;
- the search index (history/search-index.json) is every decision record, spec chapter,
  error code, example, corpus program, phase note and guide, cut into sections.

site/history/ holds the page's template, stylesheet and scripts. The page's script never
reads the index as HTML (site/history/search.mjs); scripts/test-history.mjs checks that.
"""

import html
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "https://github.com/sanjay-bhat/cairn"
SITE = "https://cairnlang.ing/"

# Files of the repository that are pages of the site: a link to one goes to the page.
SITE_PAGES = {
    "docs/history/expert.md": "history/expert/",
    "docs/history/newbie.md": "history/newbie/",
    "docs/history/story.json": "history/story/",
    "docs/history/README.md": "history/",
    "docs/roadmap.html": "roadmap/",
    "docs/quick-start.md": "quick-start/",
    "docs/your-own-program.md": "your-own-program/",
    "docs/database.md": "database/",
    "docs/threat-model.md": "threat-model/",
    "docs/promises.md": "promises/",
    "docs/road-to-1.0.md": "docs/road-to-1.0/",
    "docs/standard-library.md": "standard-library/",
    "docs/language.md": "language/",
    "docs/README.md": "docs/",
    "docs/stdlib.md": "docs/built-in-types/",
    "docs/agents.md": "docs/agents/",
    "docs/commands.md": "docs/commands/",
    "docs/packages.md": "docs/packages/",
    "docs/deploying.md": "docs/deploying/",
    "docs/editors.md": "docs/editors/",
    "docs/errors.md": "docs/errors/",
    "spec/README.md": "spec/",
}

# The spec's chapters, in order: `spec/02-types.md` is the page /spec/types/.
CHAPTERS = sorted(f for f in os.listdir(os.path.join(ROOT, "spec")) if re.match(r"^\d\d-.*\.md$", f))
SITE_PAGES.update({f"spec/{f}": f"spec/{f[3:-3]}/" for f in CHAPTERS})

# Documents that are pages of the site as they are: (file, title, description).
DOCUMENTS = [
    ("docs/quick-start.md", "Cairn quick start: run a program a model wrote",
     "Install Cairn with npm, give a program some tools, and watch one that reaches too far be refused before any of it runs."),
    ("docs/your-own-program.md", "Your own Cairn program, with a key it can't read",
     "Write a small program that calls a web service with a key, run it so that it can use the key and never see it, and test it."),
    ("docs/database.md", "A Cairn service with a database, from an empty folder",
     "Build a small web service that keeps things in SQLite: its tables, SQL the compiler checks, a transaction, tests, changing a table, and backups."),
    ("docs/packages.md", "A Cairn package of your own, from an empty folder",
     "Write a package, use it, publish it on npm, change it without breaking anybody, and take somebody else's without trusting them."),
    ("docs/threat-model.md", "Cairn's threat model: what a run of a model's program guarantees",
     "What a host can rely on when it runs a model's program in Cairn, what that rests on, what it doesn't claim, and how it was tested."),
    ("docs/promises.md", "What Cairn v0.2 promises, and what may change",
     "Which parts of Cairn stay as they are in every 0.2.x release, which may change, and how a project says which Cairn it is for."),
    ("docs/road-to-1.0.md", "The road to Cairn 1.0",
     "What comes before a version of Cairn that doesn't break programs, where each step stands, and what the next breaking release changes."),
    ("docs/standard-library.md", "Cairn's standard library: every type and member",
     "Requests, settings and secrets, JSON, time, hashes and the page: each public type and member, written from the library's own source."),
    ("docs/language.md", "Cairn for people who know TypeScript or C#",
     "What you would write and what Cairn writes, side by side: enums with data, match, Option and Result, constants, dates, sorting and maps."),
    ("docs/README.md", "Cairn's documentation",
     "Every guide, the language reference, the standard library and the error codes, in the order they are worth reading."),
    ("docs/agents.md", "Cairn for coding agents",
     "What a coding agent can ask the Cairn compiler for, how to connect one, and what to give a model that writes Cairn."),
    ("docs/stdlib.md", "Cairn's built-in types: every member",
     "Every member of string, List, Map, Set, Option, Result, the numbers and Console, with its signature and whether it can fail."),
    ("docs/commands.md", "What a `cairn` command's exit code means",
     "What each command of `cairn` ends with, for scripts, CI and agents, and which of them the npm package leaves out."),
    ("docs/deploying.md", "Deploying a Cairn service",
     "What you ship, how to start it, its memory, its logs, how it stops, and what isn't built yet."),
    ("docs/editors.md", "Cairn in your editor",
     "The language server and the editor packages."),
    ("docs/errors.md", "Every Cairn error code",
     "What each error means and what the compiler offers to do about it."),
    ("spec/README.md", "The Cairn language reference",
     "The specification of the Cairn language, chapter by chapter: syntax, types, permissions, async, AI, modules, the runtime and databases."),
]
DOCUMENTS += [
    (f"spec/{f}", f"Cairn reference: {f[3:-3].replace('-', ' ')}",
     f"Chapter {int(f[:2])} of the Cairn language's specification, with what isn't built yet marked where it is written.")
    for f in CHAPTERS
]

# What every page of the spec says first. The chapters are the whole design; which parts
# run is said here and beside each program that waits for one.
NOT_ALL_BUILT = """> **This is the design, and some of it isn't built yet.** A program marked **Not built yet**
> doesn't run today, and neither does what the text calls planned, or puts in a later phase or after
> v0.1: the chats, agents and evals of [chapter 5](05-ai.md) are the large ones, and
> [chapter 8](08-databases.md) says what its database can't do yet. `cairn check` never lets you find out late: it says C0301 of anything that
> can't run yet. To write a program, start with [the language in one page](../docs/language.md).
"""

# What the search index is cut to, so a file that grows can't make the page slow. The
# page's own limits (LIMITS in search.mjs) are a little above these.
MAX_TEXT = 6000
MAX_CODE = 3500


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        text = f.read()
    # An HTML comment in Markdown is never shown: the spec's markers for its code blocks
    # (`<!-- unchecked: why -->`, scripts/check-spec-code.py) stay out of pages and search.
    if path.endswith(".md"):
        text = re.sub(r"^<!-- .*? -->\n", "", text, flags=re.M | re.S)
    return text


def for_page(source):
    """A document as its page shows it. The spec's markers become words a reader sees: which
    programs wait for something that isn't built, and which are there to show an error."""
    with open(os.path.join(ROOT, source), encoding="utf-8") as f:
        text = f.read()

    def said(m):
        kind, why = m.group(1), re.sub(r"\s+", " ", m.group(2)).strip()
        if kind == "unchecked" and re.search(r" comes | built yet", why):
            why = re.sub(r" (?:is|are)n't built yet$", "", why)
            return f"\n**Not built yet:** {why}.\n\n"
        if kind == "expect":
            return f"\n*The compiler refuses this one, with {why}:*\n\n"
        return ""

    text = re.sub(r"^<!-- (unchecked|expect): (.*?) -->\n", said, text, flags=re.M | re.S)
    text = re.sub(r"^<!-- .*? -->\n", "", text, flags=re.M | re.S)
    if source.startswith("spec/"):
        title, rest = text.split("\n", 1)
        text = f"{title}\n\n{NOT_ALL_BUILT}{rest}"
    return text


def for_reader(text, source):
    """The same document as Markdown to fetch (`/spec/types.md`): its links are whole
    addresses, to the Markdown of the site's own pages where they have one."""

    def whole(m):
        link = m.group(2)
        if link is None:
            return m.group(0)
        path, _, anchor = link.partition("#")
        full = os.path.normpath(os.path.join(os.path.dirname(source), path)) if path else source
        if not re.match(r"^[a-z]+:", link) and any(d[0] == full for d in DOCUMENTS):
            return f"{m.group(1)}({SITE}{markdown_of(full)}{'#' + anchor if anchor else ''})"
        return f"{m.group(1)}({resolve(link, source, SITE)})"

    # From left to right, so that a link's own words may be code and code is never a link.
    link = r"(\[(?:`[^`\n]*`|[^\]`])+\])\(([^)\s]+)\)"
    return re.sub(r"^```.*?^```|" + link + r"|`[^`\n]+`", whole, text, flags=re.S | re.M)


def markdown_of(source):
    """Where a document's Markdown is on the site: `spec/types.md` for the page /spec/types/."""
    return SITE_PAGES[source].rstrip("/") + ".md"


def exists(path):
    return os.path.exists(os.path.join(ROOT, path))


def esc(s):
    return html.escape(s, quote=True)


# --------------------------------------------------------------------------- Markdown
# A small reader for the Markdown the repository's documents use: headings, paragraphs,
# lists, tables, fenced code, block quotes, and `code`, **bold**, *italic* and links
# inside a line. Everything is escaped first; the only tags in the output are the ones
# written here.


def slug(heading, seen=None):
    """A heading's anchor, made the way GitHub makes it, so one link works in both places."""
    s = re.sub(r"[`*_\[\]]|\(http[^)]*\)", "", heading).strip().lower()
    s = re.sub(r"[^\w\- ]", "", s).replace(" ", "-")
    if seen is not None:
        n = seen.get(s, 0)
        seen[s] = n + 1
        if n:
            s = f"{s}-{n}"
    return s


def resolve(link, source, home):
    """Where a link in the repository file `source` goes on the site: a page of the site
    when the file is one, the repository on GitHub otherwise. `home` is the way from the
    page being written back to the site's root."""
    if re.match(r"^[a-z]+:", link):
        return link if link.startswith(("https://", "http://", "mailto:")) else "#"
    if link.startswith("#"):
        return link
    path, _, anchor = link.partition("#")
    full = os.path.normpath(os.path.join(os.path.dirname(source), path))
    if full.startswith(".."):
        return "#"
    tail = "#" + anchor if anchor else ""
    if full in SITE_PAGES:
        return home + SITE_PAGES[full] + tail
    kind = "tree" if os.path.isdir(os.path.join(ROOT, full)) else "blob"
    return f"{REPO}/{kind}/main/{full}{tail}"


def inline(text, source, home):
    """One line's worth of Markdown as HTML."""
    out, pos = "", 0
    token = re.compile(
        r"(`+)(.+?)\1"  # code
        r"|\[([^\]]+)\]\(([^)\s]+)\)"  # [text](link)
        r"|<(https?://[^>\s]+)>"  # <https://...>
        r"|\*\*(.+?)\*\*"  # bold
        r"|(?<![\w*])\*([^*\s][^*]*?)\*(?![\w*])"  # italic
    )
    for m in token.finditer(text):
        out += esc(text[pos:m.start()])
        if m.group(2) is not None:
            out += f"<code>{esc(m.group(2))}</code>"
        elif m.group(3) is not None:
            out += f'<a href="{esc(resolve(m.group(4), source, home))}">{inline(m.group(3), source, home)}</a>'
        elif m.group(5) is not None:
            out += f'<a href="{esc(m.group(5))}">{esc(m.group(5))}</a>'
        elif m.group(6) is not None:
            out += f"<strong>{inline(m.group(6), source, home)}</strong>"
        else:
            out += f"<em>{inline(m.group(7), source, home)}</em>"
        pos = m.end()
    return out + esc(text[pos:])


def cells(row):
    row = row.strip()
    row = row[1:] if row.startswith("|") else row
    row = row[:-1] if row.endswith("|") and not row.endswith("\\|") else row
    return [c.strip().replace("\\|", "|") for c in re.split(r"(?<!\\)\|", row)]


def markdown(text, source, home, shift=0):
    """A Markdown document as HTML. Returns `(html, headings)`, where headings are
    `(level, text, anchor)`. `shift` lowers every heading by that many levels."""
    lines = text.replace("\r\n", "\n").split("\n")
    out, headings, seen = [], [], {}
    i, n = 0, len(lines)
    il = lambda s: inline(s, source, home)
    while i < n:
        line = lines[i]
        if not line.strip():
            i += 1
            continue
        fence = re.match(r"^(\s*)(```+|~~~+)\s*(\w*)", line)
        if fence:
            body, i = [], i + 1
            while i < n and not lines[i].strip().startswith(fence.group(2)):
                body.append(lines[i][len(fence.group(1)):] if lines[i].startswith(fence.group(1)) else lines[i])
                i += 1
            i += 1
            out.append(f'<pre class="code" tabindex="0"><code>{esc(chr(10).join(body))}</code></pre>')
            continue
        head = re.match(r"^(#{1,6})\s+(.*?)\s*#*$", line)
        if head:
            level = min(6, len(head.group(1)) + shift)
            anchor = slug(head.group(2), seen)
            headings.append((len(head.group(1)), head.group(2), anchor))
            out.append(f'<h{level} id="{esc(anchor)}"><a class="anchor" href="#{esc(anchor)}">{il(head.group(2))}</a></h{level}>')
            i += 1
            continue
        if line.lstrip().startswith("|") and i + 1 < n and re.match(r"^\s*\|?[\s:|-]+\|?\s*$", lines[i + 1]) and "-" in lines[i + 1]:
            head_cells = cells(line)
            i += 2
            rows = []
            while i < n and lines[i].lstrip().startswith("|"):
                rows.append(cells(lines[i]))
                i += 1
            table = "<thead><tr>" + "".join(f"<th>{il(c)}</th>" for c in head_cells) + "</tr></thead><tbody>"
            for r in rows:
                table += "<tr>" + "".join(f"<td>{il(c)}</td>" for c in r) + "</tr>"
            out.append(f'<div class="table" tabindex="0" role="region" aria-label="Table"><table>{table}</tbody></table></div>')
            continue
        if line.startswith(">"):
            body = []
            while i < n and lines[i].startswith(">"):
                body.append(lines[i][1:].lstrip())
                i += 1
            out.append(f"<blockquote>{markdown(chr(10).join(body), source, home, shift)[0]}</blockquote>")
            continue
        item = re.match(r"^(\s*)([-*]|\d+\.)\s+(.*)$", line)
        if item:
            indent = len(item.group(1))
            tag = "ol" if item.group(2)[0].isdigit() else "ul"
            items = []
            while i < n:
                m = re.match(r"^(\s*)([-*]|\d+\.)\s+(.*)$", lines[i])
                if m and len(m.group(1)) == indent:
                    items.append([m.group(3)])
                    i += 1
                elif lines[i].strip() and (len(lines[i]) - len(lines[i].lstrip())) > indent and items:
                    items[-1].append(lines[i])
                    i += 1
                elif not lines[i].strip() and i + 1 < n and (len(lines[i + 1]) - len(lines[i + 1].lstrip())) > indent and lines[i + 1].strip():
                    items[-1].append("")
                    i += 1
                else:
                    break
            rendered = ""
            for parts in items:
                first, rest = parts[0], parts[1:]
                # Lines that carry the item on join it; anything that starts a block is one.
                while rest and rest[0].strip() and not re.match(r"^\s*([-*]|\d+\.|```|~~~|\|)", rest[0]):
                    first += " " + rest.pop(0).strip()
                inner = il(first)
                if any(r.strip() for r in rest):
                    cut = min((len(r) - len(r.lstrip())) for r in rest if r.strip())
                    inner += markdown("\n".join(r[cut:] for r in rest), source, home, shift)[0]
                rendered += f"<li>{inner}</li>"
            out.append(f"<{tag}>{rendered}</{tag}>")
            continue
        if re.match(r"^\s*(-{3,}|\*{3,})\s*$", line):
            out.append("<hr>")
            i += 1
            continue
        para = []
        while i < n and lines[i].strip() and not re.match(r"^(#{1,6}\s|```|~~~|>|\s*([-*]|\d+\.)\s|\s*\|)", lines[i]):
            para.append(lines[i].strip())
            i += 1
        if not para:  # a line that looked like a block and wasn't: take it as text
            para.append(lines[i].strip())
            i += 1
        out.append(f"<p>{il(' '.join(para))}</p>")
    return "\n".join(out), headings


def plain(text):
    """Markdown as the text a search reads and shows: no table bars, no emphasis marks."""
    text = re.sub(r"```\w*\n.*?```", " ", text, flags=re.S)
    text = re.sub(r"^\s*\|?[\s:|-]+\|\s*$", " ", text, flags=re.M)
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"\*\*|(?<!\w)\*(?=\S)|(?<=\S)\*(?!\w)", "", text)
    text = re.sub(r"^\s*#+\s*", "", text, flags=re.M)
    text = re.sub(r"\s*\|\s*", " · ", text)
    text = re.sub(r"^[\s·]*[-*]\s+", "", text, flags=re.M)
    return re.sub(r"\s+", " ", text).strip(" ·")


# ----------------------------------------------------------------------- the search index


def sections(text, levels=(2,)):
    """A Markdown document cut at its headings: `(heading, anchor, body)` for each, with
    what comes before the first heading under the document's title."""
    seen, found, title, anchor, body, fenced = {}, [], None, "", [], False
    for line in text.split("\n"):
        if line.strip().startswith("```"):
            fenced = not fenced
        m = None if fenced else re.match(r"^(#{1,6})\s+(.*?)\s*#*$", line)
        if m:
            a = slug(m.group(2), seen)
            if len(m.group(1)) == 1 or len(m.group(1)) in levels:
                if title is not None and "\n".join(body).strip():
                    found.append((title, anchor, "\n".join(body)))
                title, anchor, body = m.group(2), ("" if len(m.group(1)) == 1 else a), []
                continue
        body.append(line)
    if title is not None and "\n".join(body).strip():
        found.append((title, anchor, "\n".join(body)))
    return found


def first_code(markdown_text):
    m = re.search(r"```(\w*)\n(.*?)```", markdown_text, flags=re.S)
    return m.group(2).rstrip() if m and m.group(2).strip() else None


def clean_title(t):
    return re.sub(r"[`*]", "", t).strip()


def entry(kind, title, text, url, section="", example=None):
    e = {"kind": kind, "title": clean_title(title)[:280], "section": clean_title(section)[:280],
         "text": plain(text)[:MAX_TEXT], "url": url}
    if example and example.get("code", "").strip():
        e["example"] = {"title": example["title"], "code": example["code"][:MAX_CODE],
                        "output": example.get("output", "")[:MAX_CODE], "url": example.get("url", "")}
    return e


def blob(path, anchor=""):
    return f"{REPO}/blob/main/{path}" + (f"#{anchor}" if anchor else "")


def lead_comment(source):
    """The comment a program opens with: what it is for."""
    lines = []
    for line in source.split("\n"):
        if line.startswith("//"):
            lines.append(line.lstrip("/").strip())
        elif lines or line.strip():
            break
    return " ".join(l for l in lines if not l.startswith("@"))


def document_entries(kind, path, name, url_for=None, levels=(2,), split_bullets=False):
    """One entry for each section of a Markdown file."""
    out = []
    text = read(path)
    for heading, anchor, body in sections(text, levels):
        title = name if not anchor else f"{name}: {clean_title(heading)}"
        url = url_for(anchor) if url_for else blob(path, anchor)
        code = first_code(body)
        example = {"title": f"from {path}", "code": code, "url": url} if code else None
        bullets = re.split(r"\n(?=- \*\*)", body) if split_bullets and len(body) > 1800 else [body]
        for part in bullets:
            lead = re.match(r"- \*\*(.+?)\*\*", part)
            out.append(entry(kind, title, part, url, section=lead.group(1) if lead and len(bullets) > 1 else "",
                             example=example if part is bullets[0] or first_code(part) else None))
    return out


def build_index(story, home_of_history="./"):
    """Every entry of the search index, and how many of each kind there are."""
    entries = []

    # Where a section of a document is: on its page of the site, if it has one.
    def on_site(path):
        if path not in SITE_PAGES:
            return None
        return lambda a: f"{home_of_history}../{SITE_PAGES[path]}" + (f"#{a}" if a else "")

    # Decision records: the record's summary line, then each of its sections.
    summaries = dict(re.findall(r"^\| \[(\d{4})\]\([^)]*\) \| (.*?) \| .*? \|$", read("docs/decisions/README.md"), flags=re.M))
    for name in sorted(os.listdir(os.path.join(ROOT, "docs/decisions"))):
        m = re.match(r"^(\d{4})-.*\.md$", name)
        if not m:
            continue
        path, text = f"docs/decisions/{name}", read(f"docs/decisions/{name}")
        number = m.group(1)
        title = re.match(r"^# (.*)$", text, flags=re.M).group(1)
        date = re.search(r"^- Date: (.*)$", text, flags=re.M)
        status = re.search(r"^- Status: (.*)$", text, flags=re.M)
        code = first_code(text)
        whole = {"title": f"from decision {number}", "code": code, "url": blob(path)} if code else None
        head = f"{summaries.get(number, '')}. Status: {status.group(1) if status else 'unknown'}. Date: {date.group(1) if date else 'unknown'}."
        entries.append(entry("decision", f"Decision {title}", head, blob(path), section="Summary", example=whole))
        for heading, anchor, body in sections(text):
            if not anchor:
                continue
            c = first_code(body)
            entries.append(entry("decision", f"Decision {title}", body, blob(path, anchor), section=heading,
                                 example={"title": f"from decision {number}", "code": c, "url": blob(path, anchor)} if c else None))

    # The specification, by section.
    for name in sorted(os.listdir(os.path.join(ROOT, "spec"))):
        if name.endswith(".md"):
            text = read(f"spec/{name}")
            chapter = clean_title(re.match(r"^# (.*)$", text, flags=re.M).group(1))
            entries += document_entries("spec", f"spec/{name}", f"Spec: {chapter}", url_for=on_site(f"spec/{name}"), levels=(2, 3))

    # An error only a project of several files can have: its example is a folder under
    # tests/corpus/projects, shown as its files one after another.
    def project_example(code):
        top = os.path.join(ROOT, "tests/corpus/projects")
        for name in sorted(os.listdir(top)) if os.path.isdir(top) else []:
            folder = os.path.join(top, name)
            if not (name.startswith(code + "-") and os.path.isdir(folder)):
                continue
            parts = []
            for at, _, files in sorted(os.walk(folder)):
                for f in sorted(files):
                    if f.endswith(".crn"):
                        rel = os.path.relpath(os.path.join(at, f), folder).replace(os.sep, "/")
                        parts.append(f"// {rel}\n" + read(f"tests/corpus/projects/{name}/{rel}"))
            said = f"tests/corpus/projects/{name}.stderr"
            return {"title": f"tests/corpus/projects/{name}", "code": "\n".join(parts),
                    "output": read(said) if exists(said) else "", "url": blob(f"tests/corpus/projects/{name}")}
        return None

    # Error codes: each row of docs/errors.md, with the corpus program that produces it.
    corpus = sorted(os.listdir(os.path.join(ROOT, "tests/corpus/errors")))
    used = set()
    for heading, anchor, body in sections(read("docs/errors.md")):
        for row in re.findall(r"^\| C\d{4} \|.*$", body, flags=re.M):
            code, meaning, fix = (cells(row) + ["", ""])[:3]
            program = next((f for f in corpus if f.startswith(code) and f.endswith(".crn")), None)
            example = None
            if program:
                used.add(program)
                base = f"tests/corpus/errors/{program[:-4]}"
                said = read(base + ".stderr") if exists(base + ".stderr") else ""
                example = {"title": f"tests/corpus/errors/{program}", "code": read(base + ".crn"),
                           "output": said, "url": blob(base + ".crn")}
            else:
                example = project_example(code)
            short = clean_title(meaning).split(". ")[0]
            text = meaning + (f" The compiler offers a fix: {fix}." if fix.strip() else "") + f" ({clean_title(heading)}.)"
            entries.append(entry("error", f"{code}: {short}", text, on_site("docs/errors.md")(anchor), section=heading, example=example))

    # The sample programs, with what the spec says each shows.
    shows = dict(re.findall(r"^\| \[([\w.-]+(?:\.crn|/))\]\([^)]*\) \| (.*?) \|$", read("spec/README.md"), flags=re.M))
    for name in sorted(os.listdir(os.path.join(ROOT, "examples"))):
        # A project: shown by its entry file, or a library by its first source file.
        if os.path.isfile(os.path.join(ROOT, "examples", name, "cairn.toml")):
            src = os.path.join(ROOT, "examples", name, "src")
            first = "main.crn" if os.path.isfile(os.path.join(src, "main.crn")) else sorted(f for f in os.listdir(src) if f.endswith(".crn"))[0]
            shown = f"examples/{name}/src/{first}"
            source = read(shown)
            entries.append(entry("example", f"examples/{name}/", f"{shows.get(name + '/', '')}. {lead_comment(source)}",
                                 blob(shown),
                                 example={"title": shown, "code": source, "url": blob(shown)}))
        if name.endswith(".crn"):
            source = read(f"examples/{name}")
            entries.append(entry("example", f"examples/{name}", f"{shows.get(name, '')}. {lead_comment(source)}",
                                 blob(f"examples/{name}"),
                                 example={"title": f"examples/{name}", "code": source, "url": blob(f"examples/{name}")}))

    # The corpus: programs that run (with what they print) and the other error programs.
    for folder in ("run", "errors", "valid"):
        files = sorted(os.listdir(os.path.join(ROOT, "tests/corpus", folder)))
        for name in files:
            if not name.endswith(".crn") or name in used:
                continue
            base = f"tests/corpus/{folder}/{name[:-4]}"
            source = read(base + ".crn")
            output = read(base + ".stdout") if exists(base + ".stdout") else read(base + ".stderr") if exists(base + ".stderr") else ""
            what = {"run": "A program the tests build and run; its output is checked exactly.",
                    "errors": "A program the tests expect the compiler to refuse, with the message shown.",
                    "valid": "A program with no errors that waits for a later phase to be compiled."}[folder]
            entries.append(entry("example", base + ".crn", f"{lead_comment(source)} {what}", blob(base + ".crn"),
                                 example={"title": base + ".crn", "code": source, "output": output, "url": blob(base + ".crn")}))

    # The phase notes and the roadmap.
    for n in (1, 2, 3):
        entries += document_entries("phase", f"docs/phase-{n}.md", f"Phase {n} notes", split_bullets=True)
    for number, body in re.findall(r'<span class="num">Phase (\d+)</span>(.*?)(?=<span class="num">Phase \d+</span>|</main>|\Z)', read("docs/roadmap.html"), flags=re.S):
        name = re.search(r"<h3>(.*?)</h3>", body, flags=re.S)
        text = html.unescape(re.sub(r"<[^>]+>", " ", body))
        entries.append(entry("phase", f"Roadmap: Phase {number}, {html.unescape(name.group(1)) if name else ''}", text, home_of_history + "../roadmap/"))

    # The journal of current work, when the branch being built has one.
    if exists("docs/history/journal.md"):
        entries += document_entries("journal", "docs/history/journal.md", "Journal",
                                    url_for=lambda a: home_of_history + "journal/" + (f"#{a}" if a else ""))

    # The histories themselves, and the story's panels.
    entries += document_entries("history", "docs/history/expert.md", "History, for experienced developers",
                                url_for=lambda a: home_of_history + "expert/" + (f"#{a}" if a else ""), levels=(2, 3))
    entries += document_entries("history", "docs/history/newbie.md", "History, for new developers",
                                url_for=lambda a: home_of_history + "newbie/" + (f"#{a}" if a else ""), levels=(2, 3))
    for chapter in story["chapters"]:
        for panel in chapter["panels"]:
            said = " ".join(s["text"] for s in panel.get("says", []))
            entries.append(entry("history", f"The story: {panel['title']}", f"{panel['caption']} {said}",
                                 home_of_history + f"story/#{panel['id']}", section=chapter["title"]))

    # The guides.
    for path, name in (("docs/language.md", "Cairn for people who know TypeScript or C#"), ("docs/quick-start.md", "Quick start"),
                       ("docs/your-own-program.md", "Your own program"), ("docs/database.md", "Guide: a database"), ("docs/standard-library.md", "Standard library"),
                       ("docs/deploying.md", "Guide: deploying"), ("docs/commands.md", "Guide: exit codes"), ("docs/stdlib.md", "Built-in types"),
                       ("docs/guide.md", "Guide for new contributors"), ("docs/agents.md", "Guide: connecting a coding agent"),
                       ("docs/editors.md", "Guide: editors"), ("README.md", "README"), ("CONTRIBUTING.md", "Contributing"),
                       ("AGENTS.md", "Notes for coding agents"), ("tests/corpus/README.md", "The test corpus"),
                       ("editors/README.md", "Editor packages")):
        if exists(path):
            entries += document_entries("guide", path, name, url_for=on_site(path), levels=(2, 3), split_bullets=True)

    counts = {}
    for e in entries:
        counts[e["kind"]] = counts.get(e["kind"], 0) + 1
    # An address the search page won't link to (`safeUrl` in site/history/search.mjs) is a
    # dead entry there, and scripts/test-history.mjs fails the build for it: said here, by
    # name, where the heading that made it can be changed. A heading's letters go into its
    # address as they are, so one with a letter outside ASCII (a `µ`) makes one.
    for e in entries:
        url = e.get("url") or ""
        own = url.startswith(("https://github.com/sanjay-bhat/cairn/", "https://cairnlang.ing/"))
        fits = (re.fullmatch(r"[\x21-\x7e]+", url) if own
                else re.fullmatch(r"(\.\.?/)*[A-Za-z0-9_\-./]*(#[A-Za-z0-9_\-.]*)?", url) and "//" not in url)
        if not fits or len(url) > 500:
            sys.exit(f"The search page won't link to `{e['title']}`: its address `{url}` has a character "
                     f"the page refuses. Reword the heading it comes from.")
    return entries, counts


# ------------------------------------------------------------------------------ the story
# Panels are drawn here, as SVG, from what docs/history/story.json says each one shows.
# A drawing uses classes only (no `style` attributes), so the page's Content-Security-Policy
# can refuse inline styles; history.css colours them and plays them.

W, H = 720, 340


def t(x, y, text, cls="lab", anchor="middle"):
    return f'<text x="{x}" y="{y}" class="{cls}" text-anchor="{anchor}">{esc(text)}</text>'


def hills(seed=0):
    """A far ridge in screentone and a near one in paper, the ground every panel stands on."""
    far = "M0 210 L70 150 L120 185 L200 110 L270 175 L330 140 L420 200 L500 120 L570 180 L640 135 L720 190 L720 340 L0 340 Z"
    if seed % 2:
        far = "M0 190 L90 130 L160 180 L250 125 L320 190 L410 105 L480 170 L560 140 L640 195 L720 150 L720 340 L0 340 Z"
    return (f'<path class="tone fade" d="{far}"/>'
            '<path class="ground" d="M0 262 Q180 236 360 256 T720 246 L720 340 L0 340 Z"/>')


def hiker(x, y, flip=False):
    """The maintainer: a walker with a pack."""
    s = -1 if flip else 1
    return (f'<g class="who pop" transform="translate({x} {y}) scale({s} 1)">'
            '<path class="ink fillpaper" d="M-13 0 Q-15 -34 0 -36 Q15 -34 13 0 Z"/>'
            '<path class="ink sandfill" d="M-22 -30 h9 v24 h-9 z"/>'
            '<circle class="ink fillpaper" cx="0" cy="-50" r="13"/>'
            '<path class="inkfill" d="M-13 -53 Q-8 -68 6 -63 Q14 -60 13 -51 Q4 -58 -13 -53 Z"/>'
            '<circle class="inkfill" cx="5" cy="-49" r="1.8"/>'
            '<path class="ink" d="M13 -22 L27 -30"/><path class="ink" d="M27 -44 L27 4"/>'
            '<path class="ink" d="M-6 0 L-8 16 M6 0 L8 16"/></g>')


def agent(x, y, cls=""):
    """The coding agent: a small lantern that walks beside the maintainer."""
    return (f'<g class="who pop d1 {cls}" transform="translate({x} {y})">'
            '<path class="ink" d="M0 -46 L0 -56"/><circle class="sandfill ink" cx="0" cy="-60" r="4"/>'
            '<rect class="ink fillpaper" x="-17" y="-46" width="34" height="30" rx="9"/>'
            '<circle class="inkfill" cx="-6" cy="-32" r="2.6"/><circle class="inkfill" cx="6" cy="-32" r="2.6"/>'
            '<path class="ink" d="M-5 -24 Q0 -20 5 -24"/>'
            '<path class="ink fillpaper" d="M-10 -16 h20 l-3 16 h-14 z"/>'
            '<path class="ink" d="M-5 0 v9 M5 0 v9"/></g>')


def reviewer(x, y):
    """An independent reviewer: an agent that wasn't there for the work, with a lens."""
    return (agent(x, y, "other")
            + f'<g class="pop d2" transform="translate({x + 26} {y - 22})"><circle class="ink fillpaper" r="11"/>'
              '<path class="ink thick" d="M8 8 L18 19"/></g>')


def sign_width(label):
    return max(86, 9 * len(label) + 22)


def signpost(x, y, label, chosen, delay, lift=0):
    """A sign at the end of a path: the one taken carries a flag, the others are struck out.
    `lift` raises the board, so long signs side by side don't cover each other."""
    w = sign_width(label)
    top = -92 - lift
    out = f'<g class="pop d{delay}" transform="translate({x} {y})">'
    out += f'<path class="ink thick" d="M0 0 L0 {top + 30}"/>'
    out += f'<rect class="ink {"sandfill" if chosen else "fillpaper"}" x="{-w / 2}" y="{top}" width="{w}" height="32" rx="3"/>'
    out += t(0, top + 21, label, "lab strong" if chosen else "lab")
    if chosen:
        out += f'<path class="ink sandfill" d="M0 {top} L0 {top - 26} L24 {top - 18} L0 {top - 10}"/>'
    else:
        out += '<path class="strike" d="M-9 -39 L9 -21 M9 -39 L-9 -21"/>'
    return out + "</g>"


def scene_fork(panel, index):
    """A fork in the trail: one sign for each option the record weighed."""
    options = panel["options"]
    n = len(options)
    out = hills(index)
    xs = [W * (i + 1) / (n + 1) for i in range(n)]
    order = sorted(range(n), key=lambda i: options[i].get("chosen", False))
    for i in order:
        chosen = options[i].get("chosen", False)
        cls = "trail taken draw" if chosen else "trail"
        out += f'<path class="{cls}" pathLength="1" d="M360 330 Q360 280 {xs[i]:.0f} 236"/>'
    # Boards that would touch are set at two heights, every other one raised.
    crowded = any((sign_width(options[i]["label"]) + sign_width(options[i + 1]["label"])) / 2 + 14 > xs[i + 1] - xs[i] for i in range(n - 1))
    for i in range(n):
        out += signpost(round(xs[i]), 236, options[i]["label"], options[i].get("chosen", False), 2 + i % 4, lift=46 if crowded and i % 2 else 0)
    out += hiker(300, 322) + agent(424, 326)
    return out


def scene_title(chapter, index):
    """A chapter's opening card: its number, and as many stones as chapters so far."""
    out = '<circle class="sun fade" cx="560" cy="96" r="44"/>' + hills(index)
    out += f'<text x="40" y="150" class="big">{index + 1:02d}</text>'
    x, y = 590, 262
    for k in range(min(index + 1, 11)):
        w = 74 - k * 5
        y -= 15
        out += f'<rect class="ink {"sandfill" if k == index else "stone"} drop d{1 + k % 6}" x="{x - w / 2:.0f}" y="{y}" width="{w}" height="14" rx="7"/>'
    return out


def scene_stone(panel, index):
    """A cairn with one more stone on it: something finished."""
    count = max(1, min(int(panel.get("count", 3)), 9))
    out = hills(index)
    x, y = 360, 268
    for k in range(count):
        w = 150 - k * 13
        y -= 22
        top = k == count - 1
        out += f'<rect class="ink {"sandfill" if top else "stone"} drop d{1 + k % 6}" x="{x - w / 2:.0f}" y="{y}" width="{w}" height="21" rx="10"/>'
    out += f'<path class="ink" d="M{x + 60} {y + 10} L{x + 118} {y - 16}"/>'
    out += t(x + 124, y - 20, panel.get("label", ""), "lab strong2", "start")
    if panel.get("sub"):
        out += t(x + 124, y - 2, panel["sub"], "lab dim", "start")
    return out + hiker(190, 318) + agent(120, 322)


def card(x, y, w, h, title=""):
    """A window: a sheet with a title strip."""
    out = f'<rect class="shadow" x="{x + 6}" y="{y + 6}" width="{w}" height="{h}" rx="5"/>'
    out += f'<rect class="ink fillpaper" x="{x}" y="{y}" width="{w}" height="{h}" rx="5"/>'
    out += f'<path class="ink" d="M{x} {y + 24} h{w}"/>'
    out += f'<circle class="inkfill" cx="{x + 14}" cy="{y + 12}" r="3.5"/><circle class="inkfill" cx="{x + 27}" cy="{y + 12}" r="3.5"/>'
    if title:
        out += t(x + w - 10, y + 17, title, "lab small", "end")
    return out


def stamp(x, y, text, kind):
    w = 11 * len(text) + 26
    return (f'<g class="pop d4" transform="translate({x} {y}) rotate(-7)"><rect class="stamp {esc(kind)}" x="{-w / 2}" y="-17" width="{w}" height="34" rx="5"/>'
            + t(0, 6, text, f"stamptext {esc(kind)}") + "</g>")


def scene_code(panel, index):
    """A piece of code on a sheet, and what the compiler makes of it."""
    lines = panel["lines"][:9]
    out = hills(index) + card(170, 26, 470, 44 + 24 * len(lines), panel.get("file", ""))
    for i, line in enumerate(lines):
        out += f'<text x="188" y="{74 + i * 24}" class="codeline fade d{1 + i % 6}" xml:space="preserve">{esc(line[:48])}</text>'
    if panel.get("stamp"):
        out += stamp(560, 60 + 24 * len(lines), panel["stamp"], panel.get("kind", "ok"))
    return out + agent(96, 322) + hiker(40, 318)


def scene_review(panel, index):
    """The reviewer, who wasn't there for the work, and what the review found."""
    out = hills(index) + card(60, 60, 200, 190)
    for i in range(6):
        out += f'<path class="rule" d="M78 {106 + i * 22} h{[150, 120, 164, 96, 140, 110][i]}"/>'
    for i, found in enumerate(panel["found"][:5]):
        w = 8.4 * len(found) + 30
        out += (f'<g class="pop d{2 + i}" transform="translate(398 {70 + i * 42})"><rect class="ink fillpaper" x="0" y="-18" width="{w:.0f}" height="30" rx="15"/>'
                f'<circle class="badfill" cx="16" cy="-3" r="5"/>' + t(30, 2, found, "lab", "start") + "</g>")
    return out + reviewer(310, 322)


def scene_swarm(panel, index):
    """The fuzzer: a crowd of changed programs sent at the compiler, and the few that get through."""
    out = hills(index)
    for k in range(40):
        x, y = 34 + (k % 10) * 34 + (k // 10 % 2) * 9, 70 + (k // 10) * 44 + (k * 7 % 11)
        out += f'<g class="pop d{1 + k % 6}" transform="translate({x} {y}) rotate({(k * 37) % 40 - 20})"><rect class="ink fillpaper thin" x="-11" y="-14" width="22" height="28" rx="2"/><path class="rule" d="M-6 -6 h12 M-6 0 h9 M-6 6 h12"/></g>'
    out += '<path class="trail" d="M380 150 H452"/>'
    out += card(456, 78, 150, 150, "cairn") + t(531, 150, "check", "lab") + t(531, 172, "then build", "lab")
    for k in range(int(panel.get("breaks", 3))):
        out += (f'<g class="pop d{3 + k}" transform="translate({628 + k * 26} {120 + k * 34}) rotate({k * 14 - 10})"><rect class="ink sandfill thin" x="-11" y="-14" width="22" height="28" rx="2"/>'
                + t(0, 6, "!", "lab strong") + "</g>")
    out += t(196, 286, panel.get("left", ""), "lab strong2") + t(560, 286, panel.get("right", ""), "lab strong2")
    return out


def scene_pipeline(panel, index):
    """The steps a thing goes through, with the ones that exist so far lit."""
    stages, lit = panel["stages"], int(panel.get("lit", len(panel["stages"])))
    n = len(stages)
    gap = (W - 60) / n
    out = hills(index)
    for i, stage in enumerate(stages):
        x = 30 + gap * i + 6
        w = gap - 30
        on = i < lit
        out += f'<g class="pop d{1 + i % 6}"><rect class="ink {"sandfill" if on else "fillpaper dashed"}" x="{x:.0f}" y="96" width="{w:.0f}" height="58" rx="6"/>'
        out += t(x + w / 2, 130, stage, "lab strong" if on else "lab") + "</g>"
        if i < n - 1:
            out += f'<path class="ink" d="M{x + w + 3:.0f} 125 h18 m-7 -6 l7 6 l-7 6"/>'
    if panel.get("note"):
        out += t(360, 200, panel["note"], "lab strong2")
    return out + hiker(318, 320) + agent(398, 324)


def scene_gate(panel, index):
    """A gate across the trail: what has to happen before anything passes."""
    out = hills(index) + '<path class="trail taken" d="M300 338 Q300 300 300 250"/>'
    out += '<path class="ink thick" d="M190 262 V150 M410 262 V150"/><path class="ink thick" d="M190 176 H410 M190 216 H410"/>'
    out += '<path class="ink" d="M190 176 L410 216 M190 216 L410 176"/>'
    out += f'<g class="pop d2" transform="translate(300 196)"><path class="ink" d="M-9 -4 v-9 a9 9 0 0 1 18 0 v9"/><rect class="ink sandfill" x="-15" y="-5" width="30" height="24" rx="4"/></g>'
    out += f'<g class="pop d1"><rect class="ink fillpaper" x="240" y="112" width="120" height="30" rx="3"/>' + t(300, 132, panel.get("label", "main"), "lab strong2") + "</g>"
    for i, rule in enumerate(panel.get("rules", [])[:3]):
        out += f'<g class="pop d{3 + i}">' + t(476, 172 + i * 30, rule, "lab strong2 halo", "start") + f'<path class="tick thin2" d="M446 {166 + i * 30} l5 6 l10 -13"/></g>'
    return out + hiker(110, 320) + agent(52, 324)


def scene_screens(panel, index):
    """A row of windows: the ones that were run, and the ones that are only drafts."""
    out = hills(index)
    items = panel["screens"][:9]
    per = 5 if len(items) > 5 else len(items)
    for i, item in enumerate(items):
        col, row = i % per, i // per
        count = per if row == 0 else len(items) - per
        x = (W - count * 132) / 2 + col * 132 + 8
        y = 34 + row * 122
        ok = item.get("ok", False)
        out += f'<g class="pop d{1 + i % 6}"><rect class="ink {"fillpaper" if ok else "fillpaper dashed"}" x="{x:.0f}" y="{y}" width="116" height="76" rx="5"/>'
        out += f'<path class="ink" d="M{x:.0f} {y + 16} h116"/>'
        out += (f'<path class="tick" d="M{x + 44:.0f} {y + 48} l10 10 l20 -24"/>' if ok else t(x + 58, y + 58, "?", "lab dim big2"))
        out += t(x + 58, y + 96, item["label"], "lab strong2 halo" if ok else "lab halo") + "</g>"
    return out


def scene_bars(panel, index):
    """Measurements side by side."""
    rows = panel["bars"][:5]
    most = max(r["value"] for r in rows) or 1
    out = hills(index) + card(90, 30, 540, 62 + 44 * len(rows), panel.get("file", ""))
    for i, r in enumerate(rows):
        y = 84 + i * 44
        out += t(110, y + 5, r["label"], "lab strong2" if r.get("strong") else "lab", "start")
        out += f'<rect class="ink {"sandfill" if r.get("strong") else "stone"} grow d{1 + i}" x="240" y="{y - 10}" width="{max(6, 220 * r["value"] / most):.0f}" height="20" rx="3"/>'
        out += t(612, y + 5, r.get("says", ""), "lab small", "end")
    return out


def scene_ledger(panel, index):
    """A written list: rows of a name and what it is held to."""
    rows = panel["rows"][:7]
    out = hills(index) + card(140, 24, 440, 46 + 30 * len(rows), panel.get("file", ""))
    for i, row in enumerate(rows):
        y = 72 + i * 30
        out += f'<g class="fade d{1 + i % 6}">' + t(160, y, row[0], "lab strong2", "start") + t(560, y, row[1], "lab", "end")
        out += f'<path class="rule" d="M160 {y + 9} h400"/></g>'
    return out + agent(84, 322)


def scene_banner(panel, index):
    """Words held up between two poles: a line to aim at."""
    lines = panel["lines"][:3]
    h = 46 + 34 * len(lines)
    out = '<circle class="sun fade" cx="610" cy="70" r="36"/>' + hills(index)
    out += f'<path class="ink thick" d="M92 300 V{70} M628 300 V{70}"/>'
    out += f'<rect class="shadow" x="98" y="{66}" width="536" height="{h}"/><rect class="ink sandfill pop" x="92" y="60" width="536" height="{h}"/>'
    for i, line in enumerate(lines):
        out += f'<text x="360" y="{104 + i * 34}" class="bannertext fade d{1 + i}" text-anchor="middle">{esc(line)}</text>'
    return out + hiker(330, 322) + agent(400, 326)


def scene_map(panel, index):
    """The trail of phases: the stones laid, the one being laid, and the ones ahead."""
    phases = panel["phases"]
    out = hills(index)
    pts = []
    n = len(phases)
    for i in range(n):
        x = 50 + i * (620 / max(1, n - 1))
        y = 150 + (38 if i % 2 else -18) + (i * 3)
        pts.append((x, y))
    out += '<path class="trail" d="M' + " L".join(f"{x:.0f} {y:.0f}" for x, y in pts) + '"/>'
    done = [p for p, ph in zip(pts, phases) if ph["state"] != "later"]
    if len(done) > 1:
        out += '<path class="trail taken draw" pathLength="1" d="M' + " L".join(f"{x:.0f} {y:.0f}" for x, y in done) + '"/>'
    labelled = 0
    for i, ((x, y), ph) in enumerate(zip(pts, phases)):
        cls = {"done": "sandfill", "now": "fillpaper", "later": "stone"}[ph["state"]]
        out += f'<g class="pop d{1 + i % 6}"><ellipse class="ink {cls}" cx="{x:.0f}" cy="{y:.0f}" rx="19" ry="13"/>' + t(x, y + 5, str(ph["n"]), "lab strong" if ph["state"] == "done" else "lab")
        if ph.get("label"):
            # Labels take turns below and above, at two depths, so neighbours don't collide.
            dy = [62, -58, 92, -84][labelled % 4]
            labelled += 1
            out += f'<path class="rule" d="M{x:.0f} {y + (15 if dy > 0 else -15):.0f} V{y + dy - (14 if dy > 0 else -6):.0f}"/>'
            out += t(max(90, min(W - 90, x)), y + dy, ph["label"], "lab halo")
        out += "</g>"
    return out


SCENES = {"fork": scene_fork, "stone": scene_stone, "code": scene_code, "review": scene_review, "swarm": scene_swarm,
          "pipeline": scene_pipeline, "gate": scene_gate, "screens": scene_screens, "bars": scene_bars,
          "ledger": scene_ledger, "banner": scene_banner, "map": scene_map}


def describe(panel):
    """What a panel's drawing shows, in words, for a reader who can't see it."""
    if panel.get("alt"):
        return panel["alt"]
    scene = panel["scene"]
    if scene == "fork":
        signs = "; ".join(f"{o['label']} ({'taken, with a flag' if o.get('chosen') else 'struck out'})" for o in panel["options"])
        return f"A fork in a trail, with a signpost for each option. {signs}."
    if scene == "code":
        return f"A sheet of code{', ' + panel['file'] if panel.get('file') else ''}, stamped {panel.get('stamp', '')}: " + " / ".join(l.strip() for l in panel["lines"] if l.strip())
    if scene == "ledger":
        return "A written list. " + "; ".join(f"{a}: {b}" if b else a for a, b in panel["rows"]) + "."
    if scene == "review":
        return "A reviewer with a magnifying glass beside a document, and what was found: " + "; ".join(panel["found"]) + "."
    if scene == "swarm":
        return f"A crowd of small program sheets heading for the compiler; a few come out marked. {panel.get('left', '')}; {panel.get('right', '')}."
    if scene == "pipeline":
        return "Steps in a row, joined by arrows: " + ", ".join(panel["stages"]) + (f". {panel['note']}" if panel.get("note") else ".")
    if scene == "gate":
        return f"A locked gate across the trail, marked {panel.get('label', '')}. To pass: " + ", ".join(panel.get("rules", [])) + "."
    if scene == "screens":
        return "Editor windows. " + "; ".join(f"{x['label']}: {'run and checked' if x.get('ok') else 'not run'}" for x in panel["screens"]) + "."
    if scene == "bars":
        return "Bars side by side. " + "; ".join(f"{b['label']}: {b.get('says', b['value'])}" for b in panel["bars"]) + "."
    if scene == "banner":
        return "A banner held between two poles: " + " ".join(panel["lines"])
    if scene == "map":
        return "A trail of numbered stones, one for each phase: " + ", ".join(f"{p['n']} {p['state']}" for p in panel["phases"]) + "."
    if scene == "stone":
        return f"A cairn of {panel.get('count', 3)} stones, the top one newly placed: {panel.get('label', '')}."
    return panel["title"]


def draw(panel, index):
    scene = SCENES.get(panel["scene"])
    if not scene:
        sys.exit(f"docs/history/story.json: panel {panel['id']} asks for a scene this build can't draw: {panel['scene']}")
    return scene(panel, index)


def svg(body, label):
    return (f'<svg viewBox="0 0 {W} {H}" role="img" aria-label="{esc(label)}" preserveAspectRatio="xMidYMid slice">'
            f'<rect class="sky" width="{W}" height="{H}"/>{body}</svg>')


SVG_DEFS = ('<svg class="defs" width="0" height="0" aria-hidden="true" focusable="false"><defs>'
            '<pattern id="dots" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">'
            '<circle class="dot" cx="2" cy="2" r="1.3"/></pattern>'
            '<pattern id="dots2" width="5" height="5" patternUnits="userSpaceOnUse"><circle class="dot" cx="1.5" cy="1.5" r="0.8"/></pattern>'
            "</defs></svg>")

WHO = {"maintainer": "The maintainer", "agent": "The agent", "reviewer": "The reviewer", "record": "The record", "fuzzer": "The fuzzer"}


def source_link(source, home):
    """A panel's source as a link, after checking that it exists."""
    kind, _, ref = source.partition(":")
    if kind == "decision":
        name = next((f for f in os.listdir(os.path.join(ROOT, "docs/decisions")) if f.startswith(ref + "-")), None)
        if not name:
            sys.exit(f"docs/history/story.json names decision {ref}, which isn't in docs/decisions/")
        return f'<a href="{REPO}/blob/main/docs/decisions/{name}">decision {ref}</a>'
    if kind == "commit":
        shallow = subprocess.run(["git", "rev-parse", "--is-shallow-repository"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
        there = subprocess.run(["git", "cat-file", "-e", ref + "^{commit}"], cwd=ROOT, capture_output=True).returncode == 0
        if not there and shallow == "false":
            sys.exit(f"docs/history/story.json names commit {ref}, which isn't in this repository")
        return f'<a href="{REPO}/commit/{ref}">commit {ref}</a>'
    if kind == "pr" and ref.isdigit():
        return f'<a href="{REPO}/pull/{ref}">pull request {ref}</a>'
    if kind == "release" and re.match(r"^v\d+\.\d+\.\d+$", ref):
        return f'<a href="{REPO}/releases/tag/{ref}">release {ref}</a>'
    if kind == "doc":
        path, _, anchor = ref.partition("#")
        if not exists(path):
            sys.exit(f"docs/history/story.json names {path}, which doesn't exist")
        if anchor and path.endswith(".md"):
            seen = {}
            anchors = {slug(m.group(2), seen) for m in re.finditer(r"^(#{1,6})\s+(.*?)\s*#*$", read(path), flags=re.M)}
            if anchor not in anchors:
                sys.exit(f"docs/history/story.json names {path}#{anchor}, and that file has no such heading")
        return f'<a href="{esc(resolve(ref, "README.md", home))}">{esc(path)}</a>'
    sys.exit(f"docs/history/story.json has a source this build doesn't know: {source}")


def load_story():
    story = json.loads(read("docs/history/story.json"))
    ids = set()
    for chapter in story["chapters"]:
        for key in ("id", "title", "when", "intro", "panels"):
            if key not in chapter:
                sys.exit(f"docs/history/story.json: a chapter has no `{key}`")
        for panel in chapter["panels"]:
            for key in ("id", "title", "scene", "caption", "sources"):
                if key not in panel:
                    sys.exit(f"docs/history/story.json: panel {panel.get('id', '?')} has no `{key}`")
            if panel["id"] in ids or not re.match(r"^[a-z0-9-]+$", panel["id"]):
                sys.exit(f"docs/history/story.json: panel id {panel['id']!r} is repeated or isn't letters, digits and hyphens")
            ids.add(panel["id"])
            if not panel["sources"]:
                sys.exit(f"docs/history/story.json: panel {panel['id']} names no source; every panel has to come from the record")
    return story


def story_html(story, home):
    """The story page's body: chapters of panels, complete without a script."""
    out, number = [SVG_DEFS], 0
    toc = "".join(f'<li><a href="#{esc(c["id"])}"><span>{i + 1:02d}</span>{esc(c["title"])}</a></li>' for i, c in enumerate(story["chapters"]))
    out.append(f'<nav class="chapters" aria-label="Chapters"><ol>{toc}</ol></nav>')
    for ci, chapter in enumerate(story["chapters"]):
        out.append(f'<section class="chapter" id="{esc(chapter["id"])}" aria-labelledby="{esc(chapter["id"])}-t">')
        out.append(f'<div class="panel opener" tabindex="-1"><div class="art">{svg(scene_title(chapter, ci), "Chapter " + str(ci + 1))}</div>'
                   f'<div class="words"><p class="when">{esc(chapter["when"])}</p>'
                   f'<h2 id="{esc(chapter["id"])}-t"><a class="anchor" href="#{esc(chapter["id"])}">{esc(chapter["title"])}</a></h2>'
                   f'<p class="intro">{inline(chapter["intro"], "docs/history/story.json", home)}</p></div></div>')
        for panel in chapter["panels"]:
            number += 1
            says = "".join(f'<p class="say {esc(s["who"])}"><b>{esc(WHO[s["who"]])}</b> {inline(s["text"], "docs/history/story.json", home)}</p>'
                           for s in panel.get("says", []))
            sources = " · ".join(source_link(s, home) for s in panel["sources"])
            out.append(
                f'<article class="panel" id="{esc(panel["id"])}" tabindex="-1" aria-labelledby="{esc(panel["id"])}-t">'
                f'<p class="caption"><span class="no">{number}</span>{inline(panel["caption"], "docs/history/story.json", home)}</p>'
                f'<div class="art">{svg(draw(panel, number), describe(panel))}</div>'
                f'<div class="words"><h3 id="{esc(panel["id"])}-t"><a class="anchor" href="#{esc(panel["id"])}">{esc(panel["title"])}</a></h3>'
                f'{f"<div class=bubbles>{says}</div>" if says else ""}'
                f'<p class="src">From the record: {sources}</p></div></article>')
        out.append("</section>")
    return "\n".join(out), number


def story_markdown(story):
    """The story as plain Markdown, for readers who don't want the pictures: coding agents."""
    out = ["# How Cairn got here: the story\n",
           "The illustrated version is at <https://cairnlang.ing/history/story/>. This is the same text, panel by panel. "
           "Nobody wrote down what was said aloud; where a panel has someone speaking, the words are the record's own reasons, shortened.\n"]
    number = 0
    for ci, chapter in enumerate(story["chapters"]):
        out.append(f"## Chapter {ci + 1}: {chapter['title']}\n\n{chapter['when']}. {chapter['intro']}\n")
        for panel in chapter["panels"]:
            number += 1
            out.append(f"### {number}. {panel['title']}\n\n{panel['caption']}\n")
            for s in panel.get("says", []):
                out.append(f"- {WHO[s['who']]}: {s['text']}")
            if panel.get("options"):
                out.append("- Weighed: " + "; ".join(o["label"] + (" (chosen)" if o.get("chosen") else "") for o in panel["options"]))
            out.append("- Sources: " + ", ".join(panel["sources"]) + "\n")
    return "\n".join(out)


# ------------------------------------------------------------------------------ the pages

CSP = ("default-src 'none'; script-src 'self'; style-src 'self'; "
       "font-src 'self'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'")


def check_links(path):
    """Every link in one of the histories has to lead somewhere: a file that exists and,
    for a Markdown file, a heading it has. A history that points at nothing stops the build."""
    text = re.sub(r"```.*?```", "", read(path), flags=re.S)
    own = None
    for label, link in re.findall(r"\[([^\]]+)\]\(([^)\s]+)\)", text):
        if re.match(r"^[a-z]+:", link):
            continue
        target, _, anchor = link.partition("#")
        full = os.path.normpath(os.path.join(os.path.dirname(path), target)) if target else path
        if not exists(full):
            sys.exit(f"{path} links to {link}, and {full} doesn't exist")
        if anchor and full.endswith(".md"):
            seen = {}
            anchors = {slug(m.group(2), seen) for m in re.finditer(r"^(#{1,6})\s+(.*?)\s*#*$", re.sub(r"```.*?```", "", read(full), flags=re.S), flags=re.M)}
            if anchor not in anchors:
                sys.exit(f"{path} links to {link}, and {full} has no heading with that anchor")


def toc_html(headings, depth=2):
    items = "".join(f'<li class="l{level}"><a href="#{esc(anchor)}">{esc(clean_title(text))}</a></li>'
                    for level, text, anchor in headings if 2 <= level <= depth)
    return f'<nav class="toc" aria-label="On this page"><p>On this page</p><ul>{items}</ul></nav>' if items else ""


def decision_records():
    """Every decision record: (number, title, date or "")."""
    out = []
    for name in sorted(os.listdir(os.path.join(ROOT, "docs/decisions"))):
        if re.match(r"^\d{4}-.+\.md$", name):
            text = read(f"docs/decisions/{name}")
            title = re.match(r"# \d{4}: (.+)", text)
            date = re.search(r"^- Date: (\d{4}-\d{2}-\d{2})", text, re.M)
            out.append((name[:4], title.group(1).strip() if title else name, date.group(1) if date else "", name))
    return out


JOURNAL = "docs/history/journal.md"


def journal_entries():
    """The journal's entries, oldest first: (date, title, anchor). Each is a `## YYYY-MM-DD: title` heading."""
    if not exists(JOURNAL):
        return []
    out, problems = [], []
    for heading, anchor, _ in sections(read(JOURNAL), (2,)):
        if not anchor:
            continue
        m = re.match(r"(\d{4}-\d{2}-\d{2})[^:]*: (.+)", heading)   # "2026-12-02: ..." or "2026-12-02 and 03: ..."
        if not m:
            problems.append(heading)
        else:
            out.append((m.group(1), m.group(2).strip(), anchor))
    if problems:
        sys.exit(f"{JOURNAL}: every entry's heading starts with its date, `## YYYY-MM-DD: what happened`; these don't: " + "; ".join(problems))
    return out


def named_in_newbie(text):
    """The decisions the plain-words history names: "decision 5", "decisions 3, 10 and 11", "decisions 18 to 20"."""
    got = set()
    for m in re.finditer(r"decisions?\s+(\d{1,4}(?:(?:,\s*|\s+and\s+|\s+to\s+)\d{1,4})*)", text, re.I):
        for a, b in re.findall(r"(\d+)\s+to\s+(\d+)", m.group(1)):
            got.update(range(int(a), int(b) + 1))
        got.update(int(n) for n in re.findall(r"\d+", m.group(1)))
    return got


def coverage(story):
    """What the histories are missing. Every decision record has to be in all three: a
    `### NNNN: ...` section in expert.md, a mention ("decision N") in newbie.md, and a panel
    in story.json whose sources name it. An empty list means the histories are current."""
    expert = read("docs/history/expert.md")
    newbie = named_in_newbie(read("docs/history/newbie.md"))
    drawn = {s[9:] for c in story["chapters"] for p in c["panels"] for s in p["sources"] if s.startswith("decision:")}
    missing = []
    for number, title, _, name in decision_records():
        gaps = []
        if not re.search(rf"^### {number}: ", expert, re.M):
            gaps.append(f"a `### {number}: ...` section in docs/history/expert.md")
        if int(number) not in newbie:
            gaps.append(f"a mention (\"decision {int(number)}\") in docs/history/newbie.md")
        if number not in drawn:
            gaps.append(f"a panel in docs/history/story.json with the source \"decision:{number}\"")
        if gaps:
            missing.append(f"decision {number} ({title}; docs/decisions/{name}) needs " + "; ".join(gaps))
    return missing


def require_current(story):
    missing = coverage(story)
    if missing:
        sys.exit("The histories are behind the decision records (docs/history/README.md says how to add one):\n  "
                 + "\n  ".join(missing))


def nice_date(iso):
    y, m, d = iso.split("-")
    months = "January February March April May June July August September October November December".split()
    return f"{int(d)} {months[int(m) - 1]} {y}"


def stamp_html(data, home):
    """What this copy of the pages was built from, and the newest things in it."""
    commit, release = data.get("commit"), data.get("release")
    parts = [f"Built {esc(data['built'])}"
             + (f' from <a href="{REPO}/commit/{esc(commit)}">change <code>{esc(commit)}</code></a>' if commit else "")
             + (f', after release <a href="{REPO}/releases/tag/{esc(release)}">{esc(release)}</a>' if release else "") + "."]
    records = decision_records()
    if records:
        number, title, date, name = records[-1]
        parts.append(f'Newest decision: <a href="{REPO}/blob/main/docs/decisions/{esc(name)}">{number}, {esc(title)}</a>'
                     + (f" ({nice_date(date)})" if date else "") + ".")
    entries = journal_entries()
    if entries:
        date, title, anchor = entries[-1]
        parts.append(f'Newest journal entry: <a href="{home}journal/#{esc(anchor)}">{esc(title)}</a> ({nice_date(date)}).')
    return " ".join(parts)


def latest_html(home):
    """The hub's list of what happened last, made from the journal and the decision records."""
    rows = [(date, "Journal", title, f"{home}journal/#{anchor}") for date, title, anchor in reversed(journal_entries())]
    rows += [(date, f"Decision {number}", title, f"{REPO}/blob/main/docs/decisions/{name}")
             for number, title, date, name in decision_records() if date]
    rows.sort(key=lambda r: r[0], reverse=True)   # stable: within a day, the journal first, then records in order
    return "".join(f'<li><a href="{esc(url)}"><span>{esc(kind)}</span><b>{esc(title)}</b><i>{nice_date(date)}</i></a></li>'
                   for date, kind, title, url in rows[:8])


def write_history(data, out):
    """Writes /history/ and the histories under it, with the search index."""
    shell = read("site/history/index.html")
    story = load_story()
    require_current(story)
    folder = os.path.join(out, "history")
    os.makedirs(folder)
    for name in ("history.css", "search.mjs", "page.mjs", "theme.js"):
        with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
            f.write(read(f"site/history/{name}"))

    entries, counts = build_index(story)
    with open(os.path.join(folder, "search-index.json"), "w", encoding="utf-8") as f:
        json.dump({"version": 1, "built": data["built"], "compiler": data["compiler"],
                   "commit": data.get("commit") or "", "release": data.get("release") or "",
                   "entries": entries}, f, ensure_ascii=False, separators=(",", ":"))

    def page(path, title, description, main, body_class):
        depth = path.strip("/").count("/")  # history/ is 0, history/expert/ is 1
        home = "../" * (depth + 1)
        here = "../" * depth
        if not path.startswith("history/"):
            here = home + "history/"  # the pages' stylesheet and scripts stay where they are
        # Cloudflare takes `slugs@1.3.0` for somebody's address, and hides it from whoever reads the
        # page without running its scripts, as an agent does. It leaves alone what is between these.
        main = re.sub(r"(?<![\w.@/-])([a-z0-9][\w.-]*@\d+\.\d+\.\d+)(?![^<>]*>)", r"<!--email_off-->\1<!--/email_off-->", main)
        fill = {"title": esc(title), "description": esc(description), "path": path, "home": home, "here": here or "./",
                "csp": CSP,  # nothing in it needs escaping, and quotes written as entities are harder to read
                "main": main, "class": body_class,
                "compiler": esc(data["compiler"]), "built": esc(data["built"])}
        text = shell
        for key, value in fill.items():
            if "{{" + key + "}}" not in text:
                sys.exit(f"site/history/index.html has no {{{{{key}}}}} placeholder")
            text = text.replace("{{" + key + "}}", value)
        target = os.path.join(out, path, "index.html")
        os.makedirs(os.path.dirname(target), exist_ok=True)
        with open(target, "w", encoding="utf-8") as f:
            f.write(text)

    # The hub: the search, and the way to each history.
    panels = sum(len(c["panels"]) for c in story["chapters"])
    decisions = len([f for f in os.listdir(os.path.join(ROOT, "docs/decisions")) if re.match(r"^\d{4}-", f)])
    hub = read("site/history/hub.html")
    hub_fill = {
        "entries": f"{len(entries):,}",
        "kinds": ", ".join(f"{n} {label}" for key, label in (
            ("decision", "sections of decision records"), ("spec", "sections of the spec"), ("error", "error codes"),
            ("example", "programs"), ("phase", "phase notes"), ("journal", "journal entries"),
            ("history", "pieces of these histories"), ("guide", "sections of the guides")) if (n := counts.get(key))),
        "decisions": str(decisions),
        "chapters": str(len(story["chapters"])),
        "panels": str(panels),
        "stamp": stamp_html(data, "./"),
        "latest": latest_html("./"),
        "journalcard": ('<a class="card" href="journal/"><span class="tag">The journal</span><b>As it happens</b>'
                        f"<span>{len(journal_entries())} dated entries written during the work: what was tried, what failed "
                        "and what changed the plan. The histories are written from it.</span></a>") if journal_entries() else "",
        "journallink": ('<li><a href="journal.md"><code>/history/journal.md</code></a>: the running journal, newest last</li>'
                        if journal_entries() else ""),
        "chapterlist": "".join(f'<li><a href="story/#{esc(c["id"])}"><span>{i + 1:02d}</span><b>{esc(c["title"])}</b><i>{esc(c["when"])}</i></a></li>'
                               for i, c in enumerate(story["chapters"])),
    }
    for key, value in hub_fill.items():
        if "{{" + key + "}}" not in hub:
            sys.exit(f"site/history/hub.html has no {{{{{key}}}}} placeholder")
        hub = hub.replace("{{" + key + "}}", value)
    page("history/", "The history of Cairn: every decision, at three levels",
         "How the Cairn language got to where it is: a precise account for experienced developers and coding agents, "
         "a plain one for new developers, an illustrated story, and a search over every decision, error code and example.",
         hub, "hub")

    # The two written histories, and their Markdown beside them.
    for name, path, title, description, other in (
        ("expert", "history/expert/", "The history of Cairn, for experienced developers and coding agents",
         "Every design decision behind the Cairn language in order, with the options weighed, what was built, and links to the records.",
         ("newbie", "the version for new developers")),
        ("newbie", "history/newbie/", "The history of Cairn, explained for new developers",
         "How a programming language gets built, told through Cairn's first days, with every term explained the first time it appears.",
         ("expert", "the version for experienced developers")),
    ):
        source = f"docs/history/{name}.md"
        check_links(source)
        text = read(source)
        body, headings = markdown(text, source, "../../")
        bar = (f'<p class="formats">Also as <a href="../{name}.md">plain Markdown</a> (for coding agents) · '
               f'<a href="../{other[0]}/">{other[1]}</a> · <a href="../story/">the story</a> · <a href="../">search</a></p>')
        page(path, title, description, f'<div class="doc">{toc_html(headings)}<article class="prose">{bar}{body}</article></div>', "written")
        with open(os.path.join(folder, f"{name}.md"), "w", encoding="utf-8") as f:
            f.write(text)

    body, count = story_html(story, "../../")
    intro = read("site/history/story.html").replace("{{panels}}", str(count)).replace("{{chapters}}", str(len(story["chapters"])))
    page("history/story/", "The history of Cairn, as a story",
         "A behind-the-scenes storybook of the Cairn language: every decision from the first day to today, one panel at a time.",
         intro + body, "story")
    with open(os.path.join(folder, "story.md"), "w", encoding="utf-8") as f:
        f.write(story_markdown(story))

    # The journal, as it stands in the branch being built: every entry, newest first on the
    # page (the file is written newest last).
    made = ["history/", "history/expert/", "history/newbie/", "history/story/"]
    if journal_entries():
        check_links(JOURNAL)
        text = read(JOURNAL)
        body, headings = markdown(text, JOURNAL, "../../")
        bar = ('<p class="formats">Also as <a href="../journal.md">plain Markdown</a> (for coding agents) · '
               '<a href="../expert/">the history</a> · <a href="../story/">the story</a> · <a href="../">search</a></p>')
        page("history/journal/", "The Cairn journal: the work as it happens",
             "A running record of the work on the Cairn language: what was attempted, what happened and what was decided, entry by entry.",
             f'<div class="doc">{toc_html(headings)}<article class="prose">{bar}{body}</article></div>', "written")
        with open(os.path.join(folder, "journal.md"), "w", encoding="utf-8") as f:
            f.write(text)
        made.append("history/journal/")

    # The guides and the spec, each a page and the same as Markdown. The address the quick
    # start installs from names the newest release, as the home page's does; in the
    # repository it says 0.0.X.
    for source, title, description in DOCUMENTS:
        check_links(source)
        text = for_page(source)
        if data.get("release"):
            # The page names the release itself, so it doesn't ask for the number.
            text = re.sub(r"In the repository this page says `0\.0\.X`.*?\n\n", "", text, flags=re.S)
            text = text.replace("0.0.X", data["release"].lstrip("v"))
        path = SITE_PAGES[source]
        home = "../" * path.count("/")
        body, headings = markdown(text, source, home)
        plain_copy = markdown_of(source)
        ways = [f'<a href="{home}{plain_copy}">Plain Markdown</a> (for coding agents)',
                f'<a href="{REPO}/blob/main/{source}">in the repository</a>', f'<a href="{home}history/">search</a>']
        # A chapter leads to the ones around it.
        around = ""
        if source.startswith("spec/") and source != "spec/README.md":
            at = CHAPTERS.index(source[5:])
            sides = [(CHAPTERS[at - 1], "Before")] if at else []
            sides += [(CHAPTERS[at + 1], "Next")] if at + 1 < len(CHAPTERS) else []
            links = [f'<a href="{home}spec/">All chapters</a>'] + [
                f'{word}: <a href="{home}{SITE_PAGES["spec/" + f]}">{esc(clean_title(read("spec/" + f).split(chr(10), 1)[0].lstrip("# ")))}</a>'
                for f, word in sides]
            around = f'<p class="formats">{" · ".join(links)}</p>'
        bar = f'<p class="formats">{" · ".join(ways)}</p>'
        page(path, title, description,
             f'<div class="doc">{toc_html(headings)}<article class="prose">{bar}{around}{body}{around}</article></div>', "written")
        with open(os.path.join(out, plain_copy), "w", encoding="utf-8") as f:
            f.write(for_reader(text, source))
        made.append(path)

    write_llms(out)

    data["history"] = {"entries": len(entries), "panels": count, "chapters": len(story["chapters"])}
    return made


def write_llms(out):
    """/llms.txt: what a model should read about Cairn, and where. An address in it that the
    site doesn't have stops the build."""
    text = read("site/llms.txt")
    for link in re.findall(r"\]\(([^)\s]+)\)", text):
        if not link.startswith(SITE):
            sys.exit(f"site/llms.txt: {link} isn't an address of the site")
        if not os.path.isfile(os.path.join(out, link[len(SITE):])):
            sys.exit(f"site/llms.txt: the site has no {link}")
    missing = [f for f in CHAPTERS if SITE + markdown_of("spec/" + f) not in text]
    if missing:
        sys.exit(f"site/llms.txt doesn't name {', '.join(missing)}")
    with open(os.path.join(out, "llms.txt"), "w", encoding="utf-8") as f:
        f.write(text)


if __name__ == "__main__":
    # The History pages alone, for working on them: `python3 scripts/history_site.py <folder>`.
    # The site's own build (scripts/build-site.py) is what CI and the release run.
    #
    # `--check` writes nothing: it says whether the histories are current with the records
    # (every decision in all three, every link and every panel's source real, the journal's
    # headings dated). scripts/check.sh and CI run it.
    import shutil
    if sys.argv[1:] == ["--check"]:
        story = load_story()
        require_current(story)
        for name in ("expert", "newbie"):
            check_links(f"docs/history/{name}.md")
        story_html(story, "../../")
        if journal_entries():
            check_links(JOURNAL)
        for source, _, _ in DOCUMENTS:
            check_links(source)
        build_index(story)
        print(f"The histories are current: {len(decision_records())} decisions in all three, "
              f"{sum(len(c['panels']) for c in story['chapters'])} panels, {len(journal_entries())} journal entries.")
        sys.exit(0)
    target = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target/history-only"))
    shutil.rmtree(os.path.join(target, "history"), ignore_errors=True)
    os.makedirs(os.path.join(target, "brand"), exist_ok=True)
    for name in os.listdir(os.path.join(ROOT, "brand")):
        if name.endswith((".svg", ".ico")):
            shutil.copy(os.path.join(ROOT, "brand", name), os.path.join(target, "brand", name))
    made = write_history({"built": "a working copy", "compiler": "cairn (not built)"}, target)
    print(f"Wrote {', '.join(made)} in {target}")
