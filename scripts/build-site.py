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
import json
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Programs from the test corpus, so CI already checks they build and print the right thing.
DEMOS = [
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


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return f.read()


def wrap(fragment, out, icon):
    """The roadmap and brand pages are fragments (title, style, body); wrap them in a document."""
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8") as f:
        f.write('<!doctype html>\n<html lang="en"><head><meta charset="utf-8">\n')
        f.write('<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">\n')
        f.write(f'<link rel="icon" href="{icon}">\n')
        f.write("<style>body{margin:0}img{max-width:100%}</style></head><body>\n")
        f.write(read(fragment))
        f.write("\n</body></html>\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cairn", required=True, help="the cairn binary to use")
    ap.add_argument("--out", default=os.path.join(ROOT, "_site"))
    args = ap.parse_args()
    cairn = os.path.abspath(args.cairn)
    out = os.path.abspath(args.out)
    if os.path.exists(out):
        shutil.rmtree(out)
    os.makedirs(os.path.join(out, "demos"))

    # The home page and the pages it links to.
    shutil.copy(os.path.join(ROOT, "site/index.html"), os.path.join(out, "index.html"))
    wrap("docs/roadmap.html", os.path.join(out, "roadmap/index.html"), "../brand/favicon.ico")
    wrap("brand/logo-sheet.html", os.path.join(out, "brand/index.html"), "favicon.ico")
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

    # The AI examples: they check today; the features they use compile in later phases.
    data["examples"] = []
    for slug, title, phase in EXAMPLES:
        path = os.path.join(ROOT, "examples", slug + ".crn")
        r = run([cairn, "check", path])
        if r.returncode != 0:
            sys.exit(f"examples/{slug}.crn doesn't check:\n{r.stdout}{r.stderr}")
        data["examples"].append({
            "id": slug,
            "title": title,
            "phase": phase,
            "source": read(f"examples/{slug}.crn"),
            "check": (r.stdout + r.stderr).strip().replace(ROOT + "/", ""),
        })

    # Milestone status, read from the Phase 2 plan so the page never disagrees with it.
    data["milestones"] = []
    plan = read("docs/phase-2.md")
    status = plan.split("## Status", 1)[1].split("\n## ", 1)[0]
    for line in status.splitlines():
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) == 2 and cells[0][:1] == "M" and cells[0][1:2].isdigit():
            data["milestones"].append({"name": cells[0], "status": cells[1]})
    if not data["milestones"]:
        sys.exit("couldn't read the milestone table in docs/phase-2.md")

    version = run([cairn, "--version"]).stdout.strip()
    commit = run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT).stdout.strip()
    data["compiler"] = version
    data["commit"] = commit
    with open(os.path.join(out, "data.json"), "w", encoding="utf-8") as f:
        json.dump(data, f, indent=1)
    print(f"Built the site in {out} with {version}: {len(data['demos'])} demos, "
          f"{len(data['mistakes'])} mistakes.")


if __name__ == "__main__":
    main()
