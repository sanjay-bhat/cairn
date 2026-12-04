#!/usr/bin/env python3
"""Every phase from Phase 4 on ends with a security audit and a readiness score
(docs/audits/README.md). Fails when README.md's roadmap marks such a phase as done (✅) and:

- docs/audits/phase-N-security.md or docs/audits/phase-N-readiness.md is missing;
- the readiness report has no `**Score: NN / 100**` line, or no `## Goals` section;
- the security audit lists a Critical or High finding that is still Open.

Usage: scripts/check-audits.py [--root <repository>]   (in scripts/check.sh and CI)
"""

import argparse
import os
import re
import sys

FIRST = 4  # the first phase that ends with the two reports


def problems(root):
    with open(os.path.join(root, "README.md"), encoding="utf-8") as f:
        readme = f.read()
    done = [int(n) for n, cell in re.findall(r"^\| \**(\d+)\** \| (.*?) \|", readme, flags=re.M) if "✅" in cell]
    found = []
    for n in sorted(p for p in done if p >= FIRST):
        security = os.path.join(root, "docs", "audits", f"phase-{n}-security.md")
        readiness = os.path.join(root, "docs", "audits", f"phase-{n}-readiness.md")
        for path, what in ((security, "security audit"), (readiness, "readiness score")):
            if not os.path.exists(path):
                found.append(f"Phase {n} is marked done, but its {what} isn't there: {os.path.relpath(path, root)}")
        if os.path.exists(readiness):
            with open(readiness, encoding="utf-8") as f:
                text = f.read()
            if not re.search(r"^\*\*Score: \d+(?:\.\d+)? / 100\*\*", text, flags=re.M):
                found.append(f"{os.path.relpath(readiness, root)} has no `**Score: NN / 100**` line")
            if not re.search(r"^## Goals", text, flags=re.M):
                found.append(f"{os.path.relpath(readiness, root)} has no `## Goals` section")
        if os.path.exists(security):
            with open(security, encoding="utf-8") as f:
                for line in f:
                    cells = [c.strip() for c in line.strip().strip("|").split("|")]
                    if len(cells) >= 5 and cells[1] in ("Critical", "High") and cells[-1].startswith("Open"):
                        found.append(f"{os.path.relpath(security, root)}: {cells[0]} is {cells[1]} and still open")
    return found


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    found = problems(ap.parse_args().root)
    if found:
        print("\n".join(found))
        print("\nSee docs/audits/README.md: a phase from 4 on isn't done until both reports exist and no Critical or High finding is open.")
        sys.exit(1)
    print("ok: every finished phase from 4 on has its security audit and readiness score")


if __name__ == "__main__":
    main()
