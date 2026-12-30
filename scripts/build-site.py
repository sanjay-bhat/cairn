#!/usr/bin/env python3
"""Builds the website (GitHub Pages) into a folder.

Everything the home page shows about the compiler comes from running it here, so the page
can't drift from what Cairn really does:

- the demo programs are compiled to WebAssembly and run in the visitor's browser;
- their sizes are the real sizes of the .wasm files;
- the "break it" mistakes in Two Sum show the real `cairn check` output, text and JSON.

Usage: scripts/build-site.py --cairn target/release/cairn [--out _site]
CI runs it on every push (scripts/check.sh) and deploys it from `main` (pages.yml).
"""

import argparse
import base64
import hashlib
import html
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import history_site  # noqa: E402  (the History pages: scripts/history_site.py)
import models_site  # noqa: E402  (how well models write Cairn: scripts/models_site.py)

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Programs from the test corpus, so CI already checks they build and print the right thing.
# The current phase's plan: its Status table is the milestone list on the home page.
PLAN = "docs/phase-7.md"

DEMOS = [
    ("two-sum", "Two Sum", "LeetCode #1: a `Map`, an Option instead of null, and `is` to look inside it."),
    ("bfs-grid", "Shortest path", "Breadth-first search on a grid: records as `Set` elements, and a `Deque` as the queue."),
    ("closures", "Closures", "Lambdas, functions as values, and a captured `var` that both sides share."),
    ("linked-list", "Linked list", "An enum that refers to itself, walked with `match` and `is`."),
    ("shapes-interface", "Shapes", "An enum with data, a method added with `extend`, and an exhaustive `match`."),
    ("match-tuples", "Traffic light", "`match` on a pair, with guards and a binding for the whole pair."),
    ("records", "Records", "Named arguments, `with`, deconstruction, and equality by value."),
]

# The "Why Cairn" tabs: examples/<slug>.crn, its title, and the phase that runs it.
EXAMPLES = [
    ("08-ai-triage", "Typed model calls", 6),
    ("09-ai-agent-tools", "Tools and permissions", 6),
    ("10-ai-eval", "Evals", 7),
]

# Mistakes made in examples/02-two-sum.crn: (id, title, what's done, old text, new text).
MISTAKES = [
    ("forgot-a-case", "Forget a case", "Delete the `None` arm of the `match`.",
     '    None => "no pair",\n', ""),
    ("null", "Return null", "Return `null` the C# way.",
     "    return None;\n", "    return null;\n"),
    ("typo", "Misspell a name", "Call `TwoSun` instead of `TwoSum`.",
     "let answer = TwoSum(", "let answer = TwoSun("),
    ("new", "Write `new`", "Make the map the C# way, with `new`.",
     "var seen: Map<int, int> = [:];", "var seen = new Map<int, int>();"),
]


# The playground's first programs: (id, title, where it is). The demos follow them.
PLAYGROUND = [
    ("hello", "Hello", "site/play/hello.crn"),
    ("two-sum", "Two Sum", "examples/02-two-sum.crn"),
]

# Decision 0007: what the compiler may weigh as WebAssembly, Brotli-compressed and not.
COMPILER_BUDGET = (3 * 1024 * 1024, 10 * 1024 * 1024)


# And a hello world: its .wasm plus the JavaScript beside it.
HELLO_BUDGET = (20 * 1024, 50 * 1024)
# And a program that asks a model, whose ceiling decision 0120 raised.
AI_BUDGET = (60 * 1024, 160 * 1024)
# And a service that has a model and a database (decision 0129).
SERVICE_BUDGET = (85 * 1024, 300 * 1024)


def packed_size(paths):
    """The files' size once compressed, and what compressed them. Brotli is what the
    budgets are in and what the site is served with. Where the tool isn't installed, gzip
    stands in: it compresses less, so passing with it is passing."""
    total, how = 0, "Brotli" if shutil.which("brotli") else "gzip"
    for path in paths:
        if how == "Brotli":
            # check=True: a compressor that failed would report nothing, and nothing fits any budget.
            total += len(subprocess.run(["brotli", "-q", "11", "-c", path], capture_output=True, check=True).stdout)
        else:
            import gzip
            with open(path, "rb") as f:
                total += len(gzip.compress(f.read(), 9))
    return total, how


def check_program_budget(cairn, example, what, budget):
    """Decision 0007's rows for a program: `example`, as `cairn build --release` writes it."""
    with tempfile.TemporaryDirectory() as tmp:
        wasm = os.path.join(tmp, "program.wasm")
        r = run([cairn, "build", os.path.join(ROOT, example), "--release", "-o", wasm])
        if r.returncode != 0:
            sys.exit(f"{example} didn't build:\n{r.stdout}{r.stderr}")
        files = [wasm, os.path.join(tmp, "program.mjs")]
        size = sum(os.path.getsize(f) for f in files)
        packed, how = packed_size(files)
    limit, ceiling = budget
    print(f"{what}: {size} bytes, {packed} with {how}; the budget is {ceiling} and {limit}")
    if packed > limit or size > ceiling:
        over = (f"{what} is over its size budget (decision 0007): {size} bytes, "
                f"{packed} with {how}; the budget is {ceiling} and {limit}")
        # What people get went through `wasm-opt`, which takes some 5% off. A computer without
        # it can't tell, and CI, which has it, does.
        if shutil.which("wasm-opt") or os.environ.get("CI"):
            sys.exit(over)
        print(f"warning: {over}\nwarning: `wasm-opt` isn't installed here; CI measures with it", file=sys.stderr)
    return {"bytes": size, "compressed": packed, "compression": how}


def build_compiler(out):
    """Builds the compiler for the browser (crates/cairn-wasm) into the playground's folder
    and checks it against the size budget. Returns its size and its compressed size."""
    # No path of the machine that built it goes into a file the site publishes, as for
    # the npm package (scripts/build-npm.mjs passes the same flags).
    cargo_home = os.environ.get("CARGO_HOME") or os.path.join(os.path.expanduser("~"), ".cargo")
    env = dict(os.environ, RUSTFLAGS=f"--remap-path-prefix={cargo_home}=/cargo --remap-path-prefix={ROOT}=/cairn")
    r = subprocess.run(["cargo", "build", "--quiet", "--locked", "-p", "cairn-wasm",
                        "--target", "wasm32-unknown-unknown", "--profile", "browser"],
                       cwd=ROOT, env=env, capture_output=True, text=True)
    if r.returncode != 0:
        hint = ("\nThe playground needs Rust's WebAssembly target: "
                "run `rustup target add wasm32-unknown-unknown`." if "wasm32" in r.stderr else "")
        sys.exit(f"the compiler didn't build for the browser:\n{r.stderr}{hint}")
    built = os.path.join(ROOT, "target/wasm32-unknown-unknown/browser/cairn_wasm.wasm")
    with open(built, "rb") as f:
        held = f.read()
    for leak in {os.path.expanduser("~"), cargo_home, ROOT, "/home/", "/Users/"}:
        if leak.encode() in held:
            sys.exit(f"compiler.wasm holds a path of this machine ({leak}): it isn't fit to publish")
    wasm = os.path.join(out, "play", "compiler.wasm")
    shutil.copy(built, wasm)
    size = os.path.getsize(wasm)
    packed, how = packed_size([wasm])
    limit, ceiling = COMPILER_BUDGET
    if packed > limit or size > ceiling:
        sys.exit(f"compiler.wasm is over its size budget (decision 0007): {size} bytes, "
                 f"{packed} with {how}; the budget is {ceiling} and {limit}")
    return size, packed, how


def editor_support():
    """The editors Cairn has packages for and whether each was run, read from the table in
    editors/README.md so the website can't say something that page doesn't."""
    table = read("editors/README.md").split("| Editor | What's here | Tested |", 1)[1].split("\n\n", 1)[0]
    editors = []
    for line in table.splitlines()[2:]:
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) != 3:
            continue
        name, what, tested = cells
        low = tested.lower()
        state = ("tested" if low.startswith("yes") else "partly" if "yes" in low
                 else "checked" if low.startswith("checked") else "draft")
        # "`vscode/`: an extension" reads as "An extension" on a card.
        what = re.sub(r"^`[^`]*`:\s*", "", what)
        editors.append({"name": name, "what": what[:1].upper() + what[1:], "tested": tested, "state": state})
    if len(editors) < 5 or not any(e["state"] == "tested" for e in editors):
        sys.exit("couldn't read the editors table in editors/README.md")
    return editors


def agent_outline(cairn):
    """The home page's outline with holes (site/agents/outline.crn), and what the compiler
    really says about it: as text, and the last hole's facts as data."""
    folder = os.path.join(ROOT, "site/agents")
    source = read("site/agents/outline.crn")
    text = run([os.path.abspath(cairn), "check", "outline.crn"], cwd=folder)
    said = json.loads(run([os.path.abspath(cairn), "check", "--format", "json", "outline.crn"], cwd=folder).stdout)
    holes = [d["hole"] for d in said["diagnostics"] if d.get("hole")]
    if text.returncode != 0 or len(holes) < 2 or len(holes) != len(said["diagnostics"]):
        sys.exit(f"site/agents/outline.crn should check with holes and nothing else:\n{text.stdout}{text.stderr}")
    # The tools are the server's own list, asked for as an agent would.
    asked = '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n'
    tools = [t["name"] for t in json.loads(run([os.path.abspath(cairn), "mcp"], input=asked).stdout)["result"]["tools"]]
    # The messages go to standard error; the summary line after them isn't shown.
    messages = text.stderr.split("\nChecked ")[0].rstrip()
    if "C0231" not in messages:
        sys.exit(f"`cairn check` said nothing about site/agents/outline.crn:\n{text.stdout}{text.stderr}")
    return {"source": source, "check": messages + "\n",
            "holes": holes, "tools": tools}


# The order the recordings are offered in on the home page.
RECORDED = ["vscode", "neovim", "emacs", "helix", "vim"]


def editor_recordings(out):
    """The recordings of real editors in site/editors/ (made by editors/demo/), copied into
    the site. Returns what the page needs to offer them: each one's name, the editor's
    version, and its captions."""
    src = os.path.join(ROOT, "site/editors")
    shutil.copytree(src, os.path.join(out, "editors"))
    found = []
    for rid in RECORDED:
        path = os.path.join(src, rid + ".json")
        if not os.path.exists(path):
            continue
        with open(path, encoding="utf-8") as f:
            r = json.load(f)
        for frame in r["frames"]:
            if "src" in frame and not os.path.exists(os.path.join(src, frame["src"])):
                sys.exit(f"site/editors/{rid}.json names {frame['src']}, which isn't there")
        found.append({"id": rid, "name": r["name"], "version": r["version"], "kind": r["kind"],
                      "captions": [f["caption"] for f in r["frames"]],
                      "images": [f.get("src") for f in r["frames"]] if r["kind"] == "image" else None,
                      "width": r.get("width"), "height": r.get("height")})
    if not found:
        sys.exit("there are no editor recordings in site/editors/")
    return found


def serve_card():
    """The server benchmark's card (decision 0064), from the newest file in
    bench/serve/results/. It is measured by hand on a named machine and committed, not
    run by this build: a shared machine's slowest 1% says more about its neighbours.
    `findings` in that file is written by hand after a run: what the numbers were traced
    to, which the numbers can't say for themselves."""
    folder = os.path.join(ROOT, "bench/serve/results")
    runs = sorted(f for f in os.listdir(folder) if f.endswith(".json")) if os.path.isdir(folder) else []
    if not runs:
        return ""
    with open(os.path.join(folder, runs[-1]), encoding="utf-8") as f:
        r = json.load(f)
    rows = {x["id"]: x for x in r["results"]}
    names = [("cairn", "Cairn"), ("typescript", "TypeScript"), ("rust", "Rust (native)")]
    # The TypeScript version compiled to JavaScript first is the one the bar is against
    # (decision 0080), measured since 14 December 2026.
    compiled = r["bar"].get("against") == "typescript-compiled"
    if compiled:
        names = [("cairn", "Cairn"), ("typescript-compiled", "TypeScript on Node"), ("typescript", "TypeScript on Node, run from source"), ("rust", "Rust (native)")]
    for key, _ in names:
        if key not in rows:
            sys.exit(f"bench/serve/results/{runs[-1]} has no result for {key}")

    def bars(label, field, show):
        longest = max(rows[k][field] for k, _ in names) or 1
        out = ""
        for key, name in names:
            value = rows[key][field]
            versus = "" if key == "cairn" else f'Cairn: {rows["cairn"][field] / max(value, 1e-9):.1f}× this'
            out += (f'<div class="row {key}"><span class="who">{name}</span><span class="ms">{show(value)}</span>'
                    f'<span class="vs">{versus}</span>'
                    f'<span class="track"><span class="fill" style="width:{100 * value / longest:.1f}%"></span></span></div>')
        return f'<div class="bars" role="group" aria-label="{label}, by language">{out}</div>'

    load, bar = r["load"], r["bar"]
    held = lambda x: "within" if x["ratio"] <= x["limit"] else "over"
    can = " · ".join(f'{name} {rows[key]["capacity"]:,}' for key, name in names)
    return (
        '<section class="card"><h2>A small service under load</h2>'
        "<p>Measures a server, not a loop: a service that reads a question and a conversation as JSON, builds a prompt, "
        "asks a stand-in model that answers at once, reads its reply and answers. Cairn serves it with <code>Http.Serve</code> on Node, "
        "TypeScript with Node's own <code>node:http</code>, and Rust natively with axum on tokio, as a Rust service is deployed. "
        f'Load: {load["rate"]:,} requests a second over {load["connections"]} connections for {load["seconds"]} seconds, {load["rounds"]} rounds taking turns.</p>'
        '<p><b>The slowest 1% of requests</b> (the time 99% were answered within):</p>'
        + bars("Time the slowest 1% of requests took", "p99", lambda v: f"{v:.2f} ms")
        + "<p><b>Peak memory</b> of the server's process:</p>"
        + bars("Peak memory", "peakMb", lambda v: f"{v:.0f} MB")
        + f'<p>On a JavaScript engine, the bar Cairn set itself is the TypeScript version on the same engine'
        + (', compiled to JavaScript first as one is deployed' if compiled else '')
        + f': the slowest 1% within {bar["p99"]["limit"]}× its, '
        f'and no more memory. The slowest 1% is {bar["p99"]["ratio"]:.2f}× TypeScript\'s, {held(bar["p99"])} the bar; '
        f'peak memory is {bar["memory"]["ratio"]:.2f}× TypeScript\'s, {held(bar["memory"])} it. '
        + (f'(Run from its source, TypeScript carries Node\'s type stripper in its process: against that, Cairn is '
           f'{bar["fromSource"]["p99"]:.2f}× and {bar["fromSource"]["memory"]:.2f}×.) ' if compiled else "")
        + f'This is a light load: {100 * load["rate"] / max(min(rows[k]["capacity"] for k, _ in names), 1):.0f}% of what the slowest of them can do. '
        + f'Against Rust, built natively, that is {bar["rust"]["p99"]:.1f}× and {bar["rust"]["memory"]:.0f}×: a native host for Cairn is not built, '
        f'and its target is 1.5× and 2×. {esc(r.get("findings", ""))} '
        '<a href="https://github.com/sanjay-bhat/cairn/tree/main/bench/serve">bench/serve</a> has the method and where the time goes.</p>'
        f'<p class="meta">Measured {esc(r["date"])} on {esc(r["cpu"] or "an unnamed CPU")} ({esc(r["platform"])}), Node {esc(r["node"])}, '
        f'{"with" if r["wasmOpt"] else "without"} <code>wasm-opt</code>, by hand, not by this build · Sent as fast as each answers, a second: {can}</p></section>'
    )


def crossing_cards(out, cairn):
    """Milestone 7's measurements (decisions 0065 and 0086), run by scripts/bench-crossing.mjs
    with the compiler this build made for the playground: the compiler from npm beside the
    native one, and what crossing between Cairn and JavaScript costs."""
    compiler = os.path.join(out, "play", "compiler.wasm")
    if not shutil.which("node") or not os.path.exists(compiler):
        return ""
    with tempfile.TemporaryDirectory() as tmp:
        path = os.path.join(tmp, "crossing.json")
        r = run(["node", os.path.join(ROOT, "scripts/bench-crossing.mjs"), "--cairn", cairn, "--compiler", compiler, "--quick", "--json", path])
        if r.returncode != 0:
            sys.exit(f"the crossing benchmark didn't run:\n{r.stdout}{r.stderr}")
        with open(path, encoding="utf-8") as f:
            m = json.load(f)
    ms = lambda t: f"{t:.1f} ms" if t < 10 else f"{t:.0f} ms"
    ns = lambda t: (f"{t:.1f} ns" if t < 10 else f"{t:.0f} ns") if t < 1000 else f"{t / 1000:.1f} µs" if t < 1e6 else f"{t / 1e6:.2f} ms"
    rows = "".join(
        f'<tr><td>{esc(c["title"])} ({c["files"]} files, {c["lines"]:,} lines)</td>'
        f'<td>{ms(c["check"]["native"])}</td><td>{ms(c["check"]["npm"])}</td>'
        f'<td>{ms(c["build"]["native"])}</td><td>{ms(c["build"]["npm"])}</td></tr>'
        for c in m["compile"])
    w = m["inProcess"]
    compiler_card = (
        '<section class="card"><h2>The compiler, from npm</h2>'
        '<p>The same compiler, built for WebAssembly and carried by <code>cairn-lang</code> on npm, beside the native '
        'command, each timed as the command a person types: the best of several runs.</p>'
        '<table><thead><tr><th>Project</th><th>check, native</th><th>check, npm</th><th>build, native</th><th>build, npm</th></tr></thead>'
        f'<tbody>{rows}</tbody></table>'
        f'<p>Part of each npm time is starting: Node and the compiler take {ms(m["startup"])} before any work. Once loaded, '
        f'the npm compiler checks the film recommender in {ms(w["again"])} ({ms(w["first"])} the first time), where the native '
        f'command takes {ms(m["compile"][-1]["check"]["native"])} in all.</p></section>')
    cross = "".join(
        f'<tr><td>{esc(c["title"])}</td><td>{ns(c["intoCairn"])}</td><td>{ns(c["withinTypeScript"])}</td>'
        f'<td>{ns(c["intoJavaScript"])}</td><td>{ns(c["withinCairn"])}</td></tr>'
        for c in m["crossing"])
    crossing_card = (
        '<section class="card"><h2>Crossing between Cairn and JavaScript</h2>'
        '<p>What one call costs when its values cross: TypeScript calling a Cairn function, each value copied to plain '
        'objects and checked on the way (decision 0049), and Cairn calling JavaScript through an <code>extern</code>; '
        'each beside the same call made without crossing (decision 0065).</p>'
        '<table><thead><tr><th>A call with</th><th>TypeScript → Cairn</th><th>within TypeScript</th>'
        '<th>Cairn → JavaScript</th><th>within Cairn</th></tr></thead>'
        f'<tbody>{cross}</tbody></table>'
        '<p>A value is copied, never shared, so a call carrying a large list costs in proportion to it: a hot path keeps '
        'its data on one side. <a href="https://github.com/sanjay-bhat/cairn/tree/main/bench/crossing">bench/crossing</a> '
        'has the program.</p>'
        f'<p class="meta">On {esc(m["cpu"] or "an unnamed CPU")} ({esc(m["platform"])}), Node {esc(m["node"])}, by this build.</p></section>')
    return compiler_card + crossing_card


def write_benchmarks(data, out, cairn):
    """The benchmarks page: runs scripts/bench.mjs and shows what it measured. Without
    Node the page says so, and the build goes on."""
    os.makedirs(os.path.join(out, "bench"))
    results = None
    if shutil.which("node"):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "results.json")
            r = run(["node", os.path.join(ROOT, "scripts/bench.mjs"), "--cairn", cairn, "--quick", "--json", path])
            if r.returncode != 0:
                sys.exit(f"the benchmarks didn't run:\n{r.stdout}{r.stderr}")
            with open(path, encoding="utf-8") as f:
                results = json.load(f)
    data["bench"] = results
    names = [("cairn", "Cairn"), ("typescript", "TypeScript"), ("rust", "Rust (Wasm)")]
    ms = lambda t: f"{t:.2f} ms" if t < 10 else f"{t:.1f} ms" if t < 100 else f"{t:.0f} ms"
    cards = ""
    for r in (results or {}).get("results", []):
        times = {k: r["times"][k]["min"] for k, _ in names if k in r["times"]}
        longest = max(times.values()) or 1
        rows = ""
        for key, name in names:
            if key not in times:
                continue
            # How Cairn compares, in words: a ratio under one would read as a riddle.
            if key == "cairn":
                versus = ""
            elif times["cairn"] <= times[key]:
                versus = f'Cairn is {times[key] / max(times["cairn"], 1e-9):.2f}× faster'
            else:
                versus = f'Cairn takes {times["cairn"] / max(times[key], 1e-9):.2f}× as long'
            rows += (f'<div class="row {key}"><span class="who">{name}</span><span class="ms">{ms(times[key])}</span>'
                     f'<span class="vs">{versus}</span>'
                     f'<span class="track"><span class="fill" style="width:{100 * times[key] / longest:.1f}%"></span></span></div>')
        # Left out of this build, and why: a missing row is never silent.
        missing = "".join(f"<p>{esc(name)} isn't shown: {esc(r['skipped'][key])}.</p>" for key, name in names
                          if key in r["skipped"] and not (r["id"] == "startup" and key == "typescript"))
        b = r["bytes"]
        sizes = f'Cairn ships {kb(b["cairn"])} ({kb(b["cairnWasm"])} of WebAssembly and a {kb(b["cairnLoader"])} loader)'
        if "rust" in b:
            sizes += f' · Rust ships {kb(b["rust"])} of WebAssembly'
        cards += (f'<section class="card"><h2>{esc(r["title"])}</h2>'
                  f'<p>Measures {esc(r["measures"])}. {"Timed:" if r["id"] == "startup" else "Input:"} {esc(r["unit"])}.</p>'
                  f'<div class="bars" role="group" aria-label="Time taken, by language">{rows}</div>'
                  f'{missing}<p>{esc(r["note"])}</p><p class="meta">{sizes}</p></section>')
    if not results:
        cards = '<section class="card"><p>This copy of the site was built without Node, so nothing was measured.</p></section>'
    where = (f'On {esc(results["cpu"] or "an unnamed CPU")} ({esc(results["platform"])}), in Node {esc(results["node"])} (V8 {esc(results["v8"])}). '
             + ("Both compilers' output went through <code>wasm-opt</code>." if results["wasmOpt"]
                else "<code>wasm-opt</code> wasn't installed, so nothing was optimised after the compilers.")
             if results else "Nowhere, this time.")
    fill = {
        "cards": cards + serve_card() + crossing_cards(out, cairn),
        "where": where,
        "rounds": f'{results["rounds"]} runs ({results["startupRounds"]} for start-up)' if results else "several runs",
        "compiler": esc(data["compiler"]),
        "built": esc(data["built"]),
    }
    page = read("site/bench/index.html")
    for key, value in fill.items():
        if "{{" + key + "}}" not in page:
            sys.exit(f"site/bench/index.html has no {{{{{key}}}}} placeholder")
        page = page.replace("{{" + key + "}}", value)
    with open(os.path.join(out, "bench", "index.html"), "w", encoding="utf-8") as f:
        f.write(page)


def write_playground(data, out, cairn):
    """The playground: its page, the scripts beside it, the compiler, and a loader."""
    os.makedirs(os.path.join(out, "play"))
    size, packed, how = build_compiler(out)
    data["compilerWasm"] = {"bytes": size, "compressed": packed, "compression": how}
    data["helloWorld"] = check_program_budget(cairn, "examples/01-hello.crn", "hello world", HELLO_BUDGET)
    check_program_budget(cairn, "examples/08-ai-triage.crn", "a program that asks a model", AI_BUDGET)
    check_program_budget(cairn, "tests/host/agent-small.crn", "the smallest agent", AI_BUDGET)
    check_program_budget(cairn, "tests/host/chat-small.crn", "the smallest conversation", AI_BUDGET)
    check_program_budget(cairn, "examples/18-help-desk", "a service with a model and a database", SERVICE_BUDGET)
    for name in ("compiler.mjs", "worker.mjs", "client.mjs"):
        shutil.copy(os.path.join(ROOT, "site/play", name), os.path.join(out, "play", name))
    # The loader with every part in it, since nobody knows what a visitor will write: the one
    # `cairn build` writes leaves out what its program doesn't reach.
    r = run(["node", "--input-type=module", "-e", """
        import { readFileSync, writeFileSync } from "node:fs";
        import { pathToFileURL } from "node:url";
        const play = process.argv[1];
        const { loadCompiler } = await import(pathToFileURL(`${play}/compiler.mjs`));
        writeFileSync(`${play}/loader.mjs`, (await loadCompiler(readFileSync(`${play}/compiler.wasm`))).loader);
        """, os.path.join(out, "play")])
    if r.returncode != 0:
        sys.exit(f"the playground's loader wasn't written:\n{r.stdout}{r.stderr}")
    examples = [{"id": i, "title": t, "source": read(path)} for i, t, path in PLAYGROUND]
    seen = {x["id"] for x in examples}
    examples += [{"id": d["id"], "title": d["title"], "source": d["source"], "blurb": re.sub(r"`", "", d["blurb"])}
                 for d in data["demos"] if d["id"] not in seen]
    fill = {
        "examples": json.dumps(examples).replace("</", "<\\/"),
        "compiler": esc(data["compiler"]),
        "bytes": f"{packed / 1024:.0f} KB",
    }
    page = read("site/play/index.html")
    for key, value in fill.items():
        if "{{" + key + "}}" not in page:
            sys.exit(f"site/play/index.html has no {{{{{key}}}}} placeholder")
        page = page.replace("{{" + key + "}}", value)
    with open(os.path.join(out, "play", "index.html"), "w", encoding="utf-8") as f:
        f.write(page)


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return f.read()


SITE = "https://cairnlang.ing/"
REPO = "https://github.com/sanjay-bhat/cairn"


# The header every page but the home page gets (the home page has its own): the logo and
# the word "cairn", which lead home, and links to the other pages. `{home}` is the way back
# to the home page from the page it's on. It uses the page's own colours (--bg, --fg,
# --line), which the roadmap and the brand sheet both define.
SITE_HEADER = """<script>
// The same light or dark choice as the home page.
try {{ var t = localStorage.getItem("cairn-theme"); if (t) document.documentElement.dataset.theme = t; }} catch (e) {{}}
</script>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:opsz,wght@12..96,800&display=swap">
<style>
.sitebar {{ position: sticky; top: 0; z-index: 30; background: var(--bg); border-bottom: 1px solid var(--line); }}
.sitebar div {{ max-width: 1040px; margin: 0 auto; padding: 0 16px; height: 56px; display: flex; align-items: center; gap: 22px; font: 500 14.5px "IBM Plex Sans", system-ui, sans-serif; }}
.sitebar a {{ color: var(--muted, inherit); text-decoration: none; }}
.sitebar a:hover {{ color: var(--fg); }}
.sitebar .home {{ display: flex; align-items: center; gap: 10px; color: var(--fg); margin-right: auto; }}
.sitebar .home img {{ width: 28px; height: auto; }}
.sitebar .home b {{ font: 800 24px "Bricolage Grotesque", system-ui, sans-serif; letter-spacing: -0.035em; }}
.sitebar .dark, :root[data-theme="dark"] .sitebar .light {{ display: none; }}
:root[data-theme="dark"] .sitebar .dark {{ display: block; }}
@media (prefers-color-scheme: dark) {{
  :root:not([data-theme="light"]) .sitebar .light {{ display: none; }}
  :root:not([data-theme="light"]) .sitebar .dark {{ display: block; }}
}}
</style>
<nav class="sitebar" aria-label="Site"><div>
  <a class="home" href="{home}" aria-label="Cairn home">
    <img class="light" src="{home}brand/cairn-mark.svg" alt=""><img class="dark" src="{home}brand/cairn-mark-dark.svg" alt="">
    <b>cairn</b>
  </a>
  <a href="{home}">Home</a>
  <a href="{home}docs/">Docs</a>
  <a href="{home}play/">Playground</a>
  <a href="{home}bench/">Benchmarks</a>
  <a href="{home}history/">History</a>
  <a href="{home}roadmap/">Roadmap</a>
  <a href="{home}brand/">Brand</a>
  <a href="https://github.com/sanjay-bhat/cairn">GitHub</a>
</div></nav>
"""


def wrap(fragment, out, icon, title, description, path):
    """The roadmap and brand pages are fragments (title, style, body); wrap them in a document."""
    os.makedirs(os.path.dirname(out), exist_ok=True)
    body = re.sub(r"<title>.*?</title>\s*", "", read(fragment), count=1, flags=re.S)
    with open(out, "w", encoding="utf-8") as f:
        f.write('<!doctype html>\n<html lang="en"><head><meta charset="utf-8">\n')
        f.write('<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">\n')
        f.write(f"<title>{html.escape(title)}</title>\n")
        f.write(f'<meta name="description" content="{html.escape(description)}">\n')
        f.write(f'<link rel="canonical" href="{SITE}{path}">\n')
        f.write(f'<meta property="og:title" content="{html.escape(title)}">\n')
        f.write(f'<meta property="og:description" content="{html.escape(description)}">\n')
        f.write(f'<meta property="og:image" content="{SITE}og.png">\n')
        f.write(f'<link rel="icon" href="{icon}">\n')
        f.write("<style>body{margin:0}img{max-width:100%}</style></head><body>\n")
        f.write(SITE_HEADER.format(home="../"))
        f.write(body)
        f.write("\n</body></html>\n")


# ----------------------------------------------------------------------------- highlighting
# The same rules as the page's own script (`highlight` in site/index.html), so the HTML this
# writes is what the script would draw: the page is complete before any script runs.

KEYWORDS = {
    "crn": "let var if else match when while for foreach in return break continue record class enum interface extend public static async await uses using test eval is with true false this panic new null where",
    "cs": "using public static class void var for foreach if else return new null switch out int true false in is struct readonly namespace",
    "rs": "use fn let mut for in if else return match struct enum impl pub mod super self Some None Ok Err true false as ref",
}
TYPES = re.compile(r"^(int|long|byte|float|double|bool|string|void|i32|i64|u8|usize|f64|str|Self|String)$")
TOKEN = re.compile(
    r'(//.*)|(\$?"(?:\\.|[^"\\])*")|(#\[[^\]]*\]|\[[A-Z][A-Za-z]*(?:\([^)\]]*\))?\])'
    r"|(\b\d[\d_]*(?:\.\d+)?[A-Za-z]?\b)|([A-Za-z_]\w*!?)"
)


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace('"', "&quot;")


def highlight(line, lang):
    kw = set(KEYWORDS[lang].split())
    out, last = "", 0
    for m in TOKEN.finditer(line):
        out += esc(line[last:m.start()])
        t = m.group(0)
        com, string, attr, num, word = m.groups()
        cls = ""
        if com:
            cls = "t-com"
        elif string:
            cls = "t-str"
        elif attr:
            cls = "t-attr"
        elif num:
            cls = "t-num"
        elif word and word in kw:
            cls = "t-kw"
        elif word and (TYPES.match(word) or word[0].isupper()):
            cls = "t-ty"
        elif word and word.endswith("!"):
            cls = "t-attr"
        out += f'<span class="{cls}">{esc(t)}</span>' if cls else esc(t)
        last = m.end()
    return out + esc(line[last:])


def render(source, lang):
    """Code as numbered lines, exactly as the page's `render` draws it."""
    lines = re.sub(r"\n$", "", source).split("\n")
    return "".join(
        f'<div class="ln " data-i="{i}"><span class="no">{i + 1}</span><span>{highlight(l, lang) or " "}</span></div>'
        for i, l in enumerate(lines)
    )


def ticks(s):
    """`code` in a sentence."""
    return re.sub(r"`([^`]+)`", r"<code>\1</code>", esc(s))


def kb(n):
    return f"{n} B" if n < 1024 else f"{n / 1024:.1f} KB"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cairn", required=True, help="the cairn binary to use")
    ap.add_argument("--out", default=os.path.join(ROOT, "_site"))
    ap.add_argument("--base", default="/", help="the path the site is served under ('/cairn/' on GitHub Pages)")
    args = ap.parse_args()
    cairn = os.path.abspath(args.cairn)
    out = os.path.abspath(args.out)
    # Emptied rather than removed, so a local server pointed at the folder keeps working.
    os.makedirs(out, exist_ok=True)
    for name in os.listdir(out):
        path = os.path.join(out, name)
        shutil.rmtree(path) if os.path.isdir(path) else os.remove(path)
    os.makedirs(os.path.join(out, "demos"))

    # The home page and the pages it links to.
    wrap("docs/roadmap.html", os.path.join(out, "roadmap/index.html"), "../brand/favicon.ico",
         "Cairn roadmap: phases 0 to 9",
         "What each phase of the Cairn language delivers, what it needs, and where the work is now.",
         "roadmap/")
    wrap("brand/logo-sheet.html", os.path.join(out, "brand/index.html"), "favicon.ico",
         "Cairn brand: logo and colours",
         "The Cairn logo in every variant, its colours and the rules for using it.",
         "brand/")
    for name in os.listdir(os.path.join(ROOT, "brand")):
        if name.endswith((".svg", ".ico")):
            shutil.copy(os.path.join(ROOT, "brand", name), os.path.join(out, "brand", name))
    shutil.copytree(os.path.join(ROOT, "brand/png"), os.path.join(out, "brand/png"))

    data = {"demos": [], "twoSum": {}, "mistakes": []}

    for slug, title, blurb in DEMOS:
        src_path = os.path.join(ROOT, "tests/corpus/run", slug + ".crn")
        wasm = os.path.join(out, "demos", slug + ".wasm")
        r = run([cairn, "build", src_path, "--release", "-o", wasm])
        if r.returncode != 0:
            sys.exit(f"demo {slug} didn't build:\n{r.stdout}{r.stderr}")
        data["demos"].append({
            "id": slug,
            "title": title,
            "blurb": blurb,
            "source": read(f"tests/corpus/run/{slug}.crn"),
            "expected": read(f"tests/corpus/run/{slug}.stdout"),
            "wasm": f"demos/{slug}.wasm",
            "loader": f"demos/{slug}.mjs",
            "bytes": os.path.getsize(wasm),
        })

    # The landscape on the home page is computed by a Cairn program, run in the browser.
    os.makedirs(os.path.join(out, "art"))
    art_wasm = os.path.join(out, "art", "landscape.wasm")
    r = run([cairn, "build", os.path.join(ROOT, "site/art/landscape.crn"), "--release", "-o", art_wasm])
    if r.returncode != 0:
        sys.exit(f"site/art/landscape.crn didn't build:\n{r.stdout}{r.stderr}")
    shutil.copy(os.path.join(ROOT, "site/art.js"), os.path.join(out, "art.js"))
    shutil.copy(os.path.join(ROOT, "site/sky.js"), os.path.join(out, "sky.js"))
    data["art"] = {"source": read("site/art/landscape.crn"), "bytes": os.path.getsize(art_wasm)}

    two_sum = read("examples/02-two-sum.crn")
    r = run([cairn, "check", os.path.join(ROOT, "examples/02-two-sum.crn")])
    data["twoSum"] = {
        "cairn": two_sum,
        "csharp": read("site/two-sum/TwoSum.cs"),
        "rust": read("site/two-sum/two_sum.rs"),
        "check": (r.stdout + r.stderr).strip().replace(ROOT + "/", ""),
    }

    with tempfile.TemporaryDirectory() as tmp:
        for mid, title, what, old, new in MISTAKES:
            if two_sum.count(old) != 1:
                sys.exit(f"mistake {mid}: {old!r} should appear once in examples/02-two-sum.crn")
            broken = two_sum.replace(old, new)
            path = os.path.join(tmp, "two-sum.crn")
            with open(path, "w", encoding="utf-8") as f:
                f.write(broken)
            text = run([cairn, "check", path], cwd=tmp)
            js = run([cairn, "check", "--format", "json", path], cwd=tmp)
            if text.returncode == 0:
                sys.exit(f"mistake {mid} gave no error")
            report = json.loads(js.stdout)
            for d in report["diagnostics"]:
                d["file"] = "two-sum.crn"
            # Apply each error's first fix, as an editor or agent would, and check again.
            edits = [e for d in report["diagnostics"] if d["fixes"] for e in d["fixes"][0]["edits"]]
            data_bytes = broken.encode("utf-8")
            for e in sorted(edits, key=lambda e: e["span"]["start"], reverse=True):
                sp = e["span"]
                data_bytes = data_bytes[: sp["start"]] + e["replacement"].encode("utf-8") + data_bytes[sp["end"]:]
            fixed = data_bytes.decode("utf-8")
            with open(path, "w", encoding="utf-8") as f:
                f.write(fixed)
            after = run([cairn, "check", path], cwd=tmp)
            if after.returncode != 0:
                sys.exit(f"mistake {mid}: the fix doesn't check cleanly:\n{after.stdout}{after.stderr}")
            data["mistakes"].append({
                "id": mid,
                "title": title,
                "what": what,
                "source": broken,
                "text": (text.stdout + text.stderr).replace(path, "two-sum.crn").strip(),
                "json": report,
                "fixed": fixed,
                "fixedCheck": (after.stdout + after.stderr).strip(),
            })

    # The AI examples. The first builds. The others' types are right, and what they use is
    # built in a later phase, which `cairn check` says of them (C0301, decision 0106). Any
    # other error is a mistake in the example.
    data["examples"] = []
    for slug, title, phase in EXAMPLES:
        path = os.path.join(ROOT, "examples", slug + ".crn")
        r = run([cairn, "check", path])
        report = json.loads(run([cairn, "check", "--format", "json", path]).stdout)
        wrong = [d for d in report["diagnostics"] if d["severity"] == "error" and d["code"] != "C0301"]
        if wrong or (r.returncode != 0 and not report["diagnostics"]):
            sys.exit(f"examples/{slug}.crn doesn't check:\n{r.stdout}{r.stderr}")
        data["examples"].append({
            "id": slug,
            "title": title,
            "phase": phase if report["diagnostics"] else None,
            "source": read(f"examples/{slug}.crn"),
            "check": (r.stdout + r.stderr).strip().replace(ROOT + "/", ""),
        })

    # Milestone status, read from the current phase's plan so the page never disagrees with it.
    data["milestones"] = []
    plan = read(PLAN)
    status = plan.split("## Status", 1)[1].split("\n## ", 1)[0]
    for line in status.splitlines():
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) == 2 and cells[0][:1] == "M" and cells[0][1:2].isdigit():
            # One that left the phase isn't one of its milestones any more.
            if not cells[1].startswith("Moved to"):
                data["milestones"].append({"name": cells[0], "status": cells[1]})
    if not data["milestones"]:
        sys.exit(f"couldn't read the milestone table in {PLAN}")

    # Phase names from the roadmap page, and which are done or current from the README.
    names = dict(re.findall(r'<span class="num">Phase (\d+)</span>.*?<h3>(.*?)</h3>', read("docs/roadmap.html"), flags=re.S))
    data["phases"] = []
    for n, cell in re.findall(r"^\| \**(\d+)\** \| (.*?) \|", read("README.md"), flags=re.M):
        # "← now" first: a phase whose work is done stays the current one until its last
        # pull request merges, and its row says both (README.md, the Phase 4 row).
        state = "now" if "← now" in cell else "done" if "✅" in cell else "later"
        data["phases"].append({"n": int(n), "name": names.get(n, cell), "state": state, "done": "✅" in cell})
    if not any(p["state"] == "now" for p in data["phases"]):
        sys.exit("couldn't find the current phase in README.md's roadmap table")

    # The newest release, for the download commands. Without `gh` (or offline) the page
    # links to the releases instead.
    r = run(["gh", "release", "list", "--repo", "sanjay-bhat/cairn", "--limit", "1", "--json", "tagName", "-q", ".[0].tagName"])
    data["release"] = r.stdout.strip() if r.returncode == 0 and r.stdout.strip().startswith("v") else None

    version = run([cairn, "--version"]).stdout.strip()
    commit = run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT).stdout.strip()
    data["compiler"] = version
    data["commit"] = commit
    # When the commit was made, as "30 November 2026".
    stamp = run(["git", "show", "-s", "--format=%cd", "--date=format:%-d %B %Y", "HEAD"], cwd=ROOT).stdout.strip()
    data["built"] = stamp
    data["editors"] = editor_support()
    data["agents"] = agent_outline(cairn)
    data["recordings"] = editor_recordings(out)
    write_playground(data, out, cairn)
    write_benchmarks(data, out, cairn)
    # Milestone 9: how well models write Cairn, from bench/models/results/.
    models_site.write_models(data, out)
    # The History section: three histories and a search index, from docs/ and the corpus.
    history_pages = history_site.write_history(data, out)
    with open(os.path.join(out, "data.json"), "w", encoding="utf-8") as f:
        json.dump(data, f, indent=1)
    write_pages(data, out, args.base, history_pages)
    secure(out, args.base)
    c = data["compilerWasm"]
    print(f"Built the site in {out} with {version}: {len(data['demos'])} demos, "
          f"{len(data['mistakes'])} mistakes, the playground "
          f"(compiler.wasm: {c['bytes'] // 1024} KB, {c['compressed'] // 1024} KB with {c['compression']}; "
          f"hello world: {data['helloWorld']['compressed'] / 1024:.1f} KB), and the History pages "
          f"({data['history']['panels']} panels, {data['history']['entries']} search entries).")


def numbers(data):
    """The number strip under "Where it's at": what has been made, counted when the site is built."""
    two_sum = next(d for d in data["demos"] if d["id"] == "two-sum")
    models = data["models"]["models"]
    first = sum(m["first"] for m in models) / max(1, sum(m["n"] for m in models))
    tasks = len([t for t in os.listdir(os.path.join(ROOT, "bench/models/tasks")) if not t.startswith(".")])
    codes = len(re.findall(r"^\| C\d{4} \|", read("docs/errors.md"), flags=re.M))
    decisions = len([f for f in os.listdir(os.path.join(ROOT, "docs/decisions")) if re.match(r"\d{4}-", f)])
    cells = [(kb(two_sum["bytes"]), "two-sum.wasm, all of it"),
             (f"{first:.0%}", f"right first time, {len(models)} models"),
             (str(codes), "error codes with examples"),
             (str(decisions), "decisions written down")]
    return "".join(f'<div><b>{n}</b><span>{esc(what)}</span></div>' for n, what in cells)


def pebble_labels(data):
    """The pebbles in "Built for AI": two or three words each; a tap shows the proof."""
    two_sum = next(d for d in data["demos"] if d["id"] == "two-sum")
    return [("null", "no null"), ("uses", "uses: Net"), ("fixes", "fixes as data"),
            ("size", kb(two_sum["bytes"])), ("tests", "tests built in"), ("evals", "evals in CI")]


def finished(m):
    """A milestone that runs: "Done", "Merged" or "Built", as the phase's plan says. The site is built from what is on
    `main`, so built is released: two phases' readiness reports found the page calling "soon" what anybody could run."""
    return m["status"].lower().startswith(("done", "merged", "built")) and not m["status"].lower().startswith("built in part")


def write_pages(data, out, base, more_pages=()):
    """Fills the home page's `{{placeholders}}` and writes the files search engines want."""
    demo, example, now = data["demos"][0], data["examples"][0], next(p for p in data["phases"] if p["state"] == "now")
    # A milestone's name inside a sentence: its first letter in lower case, the rest as written.
    plain = lambda m: (lambda n: n[:1].lower() + n[1:])(m["name"].split(". ", 1)[1])
    done = [plain(m) for m in data["milestones"] if finished(m)]
    todo = [plain(m) for m in data["milestones"] if not finished(m)]
    # The status sign under the headline: what runs today, in a few words (decision 0032).
    by_name = {m["name"].split(".")[0]: finished(m) for m in data["milestones"]}
    # Phases 1 to 6 are done, and of Phase 7 what its plan's table says.
    signs = [("language", True), ("agent tools", True), ("hosts", True),
             ("permissions", True), ("database", True), ("AI library", True),
             ("files", by_name.get("M1", True)), ("evals", by_name.get("M3", True))]
    langs = [("cs", "C#", "TwoSum.cs", "csharp"), ("rs", "Rust", "two_sum.rs", "rust"), ("crn", "Cairn", "two-sum.crn", "cairn")]
    panes = ""
    lines_of = {}
    for lid, name, file, key in langs:
        src = data["twoSum"][key]
        count = len([l for l in src.split("\n") if l.strip()])
        lines_of[lid] = count
        panes += (f'<div class="card" data-lang="{lid}"><div class="panehead"><span class="dot" style="background:var(--{lid})"></span>'
                  f'<b>{name}</b><span class="file">{file}</span><span class="lines">{count} lines</span></div>'
                  f'<pre class="code" tabindex="0" role="region" aria-label="Two Sum in {name}">{render(src, lid)}</pre></div>')
    fill = {
        "data": json.dumps(data).replace("</", "<\\/"),
        "phase_pill": f"Phase {now['n']} · {len(done)} of {len(data['milestones'])}",
        "status": "".join(
            f'<span class="chip ok">{name}</span>' if ok else f'<span class="chip later">{name} <small>{rest[0] if rest else "soon"}</small></span>'
            for name, ok, *rest in signs),
        "today": ("<b>Runs today:</b> numbers, strings, functions, records, classes, enums, generics, interfaces, "
                  "closures, lists, maps, sets and bytes; programs of many files, async code, HTTP and JSON; "
                  "permissions checked by the compiler and granted by the host; JavaScript bindings and TypeScript types, on seven hosts; "
                  "a database, typed model calls, agents and conversations"
                  + (f"; plus {', '.join(done)}. " if done else ". ")
                  + (f"<b>Still to come in Phase {now['n']}:</b> {', '.join(todo)}. " if todo
                     else f"Every milestone of Phase {now['n']} is done. ")),
        "demotabs": "".join(f'<button role="tab" aria-selected="{"true" if i == 0 else "false"}" data-id="{d["id"]}">{esc(d["title"])}</button>' for i, d in enumerate(data["demos"])),
        "demoblurb": ticks(demo["blurb"]),
        "democode": render(demo["source"], "crn"),
        "demostat": f'<b>{demo["id"]}.wasm</b> · {kb(demo["bytes"])}',
        "panes": panes,
        "bicode": render(data["twoSum"]["cairn"], "crn"),
        "biout": esc(data["twoSum"]["check"]),
        "whytabs": "".join(f'<button class="whytab" role="tab" aria-selected="{"true" if i == 0 else "false"}" data-id="{x["id"]}"><b>{esc(x["title"])}</b><span>examples/{x["id"]}.crn</span></button>' for i, x in enumerate(data["examples"]))
                   + '<button class="whytab" role="tab" aria-selected="false" data-id="holes"><b>Holes for agents</b><span>outline.crn</span></button>',
        "whyfile": f'examples/{example["id"]}.crn',
        "whycode": render(example["source"], "crn"),
        "track": "".join(f'<div class="phase {p["state"]}"><span class="n">PHASE {p["n"]}</span><b>{esc(p["name"])}</b><span class="st">{"✓ done" if p["done"] else "● now" if p["state"] == "now" else "planned"}</span></div>' for p in data["phases"]),
        # One row of names: ✓ tested, ◐ partly, ○ not yet. What each means is on the
        # editors' own page (editors/README.md), where the table is.
        "editors": "".join(
            f'<span class="ed {e["state"]}" title="{esc({"tested": "tested on every change", "partly": "partly tested", "checked": "checked", "draft": "not tested yet"}[e["state"]])}">'
            f'{ {"tested": "✓", "partly": "◐", "checked": "◐", "draft": "○"}[e["state"]] } {esc(e["name"])}</span>'
            for e in data["editors"]),
        "agentout": esc(data["agents"]["check"]),
        "twosum_head": f"Two Sum: {lines_of['cs']} lines of C#, {lines_of['rs']} of Rust, {lines_of['crn']} of Cairn.",
        # v0.1 ended Phase 5 (decision 0096), and each phase since adds to it.
        "progress_head": f"Phase {now['n']}, on top of v0.1.",
        "numbers": numbers(data),
        "pebbles": "".join(f'<button class="pebble" data-id="{pid}" aria-expanded="false"><span>{label}</span></button>'
                           for pid, label in pebble_labels(data)),
        "edtabs": "".join(
            f'<button role="tab" aria-selected="{"true" if i == 0 else "false"}" data-id="{r["id"]}">{esc(r["name"])}</button>'
            for i, r in enumerate(data["recordings"])),
        # Before any script runs: the first recording's last picture, so the page shows
        # a real editor even with scripts off.
        "edfirst": (lambda r: f'<img src="editors/{r["images"][1]}" width="{r["width"]}" height="{r["height"]}" alt="{esc(r["captions"][1])}">'
                    if r["kind"] == "image" else "")(data["recordings"][0]),
        "edfirstcap": esc(data["recordings"][0]["captions"][1]),
        "editorcount": str(sum(1 for e in data["editors"] if e["state"] in ("tested", "partly", "checked"))),
        "ms": "".join(f'<div class="{"done" if finished(m) else ""}">{esc(m["name"])}<i>{esc(re.split("[;:(,]", m["status"])[0].strip().lower())}</i></div>' for m in data["milestones"]),
        "built": (
            "The Cairn compiler made every example, error message and landscape on this page."
            + f' Built {data["built"]} from <a href="{REPO}/commit/{data["commit"]}">this change</a>.'
            + (f' Newest release: <a href="{REPO}/releases/tag/{data["release"]}">{data["release"]}</a>.' if data["release"] else "")
        ),
        "artcode": render(data["art"]["source"], "crn"),
        "artbytes": kb(data["art"]["bytes"]),
    }
    page = read("site/index.html")
    for key, value in fill.items():
        if "{{" + key + "}}" not in page:
            sys.exit(f"site/index.html has no {{{{{key}}}}} placeholder")
        page = page.replace("{{" + key + "}}", value)
    left = re.findall(r"\{\{\w+\}\}", page)
    if left:
        sys.exit(f"site/index.html has placeholders nothing fills: {left}")
    with open(os.path.join(out, "index.html"), "w", encoding="utf-8") as f:
        f.write(page)
    with open(os.path.join(out, "robots.txt"), "w") as f:
        f.write(f"User-agent: *\nAllow: /\nSitemap: {SITE}sitemap.xml\n")
    with open(os.path.join(out, "sitemap.xml"), "w") as f:
        urls = "".join(f"<url><loc>{SITE}{p}</loc></url>" for p in ["", "play/", "bench/", "bench/models/", "roadmap/", "brand/", *more_pages])
        f.write(f'<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{urls}</urlset>\n')
    with open(os.path.join(out, "404.html"), "w", encoding="utf-8") as f:
        f.write(read("site/404.html").replace("{{base}}", base))
    if os.path.exists(os.path.join(ROOT, "site/og.png")):
        shutil.copy(os.path.join(ROOT, "site/og.png"), os.path.join(out, "og.png"))


FONT_LINK = re.compile(r'<link rel="stylesheet" href="https://fonts\.googleapis\.com/[^"]*">\n?')
FONT_HINT = re.compile(r'<link rel="preconnect" href="https://fonts\.(?:googleapis|gstatic)\.com"[^>]*>\n?')
INLINE_SCRIPT = re.compile(r"<script(?P<attrs>[^>]*)>(?P<body>.*?)</script>", re.S)

# What every response says, whatever the page (Cloudflare Pages reads `_headers`).
HEADERS = [
    "Strict-Transport-Security: max-age=31536000; includeSubDomains",
    "X-Content-Type-Options: nosniff",
    "X-Frame-Options: DENY",
    "Referrer-Policy: strict-origin-when-cross-origin",
    "Cross-Origin-Opener-Policy: same-origin",
    "Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=(), interest-cohort=()",
]


def secure(out, base):
    """The fonts served from the site itself, and the headers that contain a mistake.

    Every page's link to a font host becomes a link to `fonts/fonts.css`, so that no
    visitor is reported to one and the policy below can name this site alone. Then the
    Content-Security-Policy: nothing loads but from the site, and the only inline scripts
    that run are the ones this build wrote, named by their hashes. A script injected
    through a bug in a page has no hash and doesn't run.
    """
    shutil.copytree(os.path.join(ROOT, "site/fonts"), os.path.join(out, "fonts"))
    hashes = []
    for folder, _, names in os.walk(out):
        for name in names:
            if not name.endswith(".html"):
                continue
            path = os.path.join(folder, name)
            with open(path, encoding="utf-8") as f:
                page = f.read()
            fixed, n = FONT_LINK.subn(f'<link rel="stylesheet" href="{base}fonts/fonts.css">\n', page)
            fixed = FONT_HINT.sub("", fixed)
            if "fonts.googleapis.com" in fixed or "fonts.gstatic.com" in fixed:
                sys.exit(f"{path} still names a font host: the policy would refuse it")
            if fixed != page:
                with open(path, "w", encoding="utf-8") as f:
                    f.write(fixed)
            for m in INLINE_SCRIPT.finditer(fixed):
                attrs = m.group("attrs")
                if "src=" in attrs or "application/json" in attrs or "application/ld+json" in attrs:
                    continue  # a file is covered by 'self'; data isn't run
                digest = base64.b64encode(hashlib.sha256(m.group("body").encode("utf-8")).digest()).decode()
                if digest not in hashes:
                    hashes.append(digest)
            if re.search(r"<[^>]+\son[a-z]+=", fixed):
                sys.exit(f"{path} has an inline event handler (onclick=...): the policy refuses those; use addEventListener")
    scripts = " ".join(f"'sha256-{h}'" for h in sorted(hashes))
    csp = ("default-src 'none'; "
           f"script-src 'self' 'wasm-unsafe-eval' {scripts}; "
           "worker-src 'self'; connect-src 'self'; img-src 'self' data:; media-src 'self'; "
           "style-src 'self' 'unsafe-inline'; font-src 'self'; manifest-src 'self'; "
           "frame-ancestors 'none'; base-uri 'none'; form-action 'none'")
    if len(csp) > 1900:
        sys.exit(f"the Content-Security-Policy is {len(csp)} characters, and Cloudflare stops at 2000: move an inline script into a file")
    with open(os.path.join(out, "_headers"), "w", encoding="utf-8") as f:
        f.write("# Written by scripts/build-site.py (secure): don't edit.\n/*\n")
        for h in [*HEADERS, f"Content-Security-Policy: {csp}"]:
            f.write(f"  {h}\n")
    return csp


if __name__ == "__main__":
    main()
