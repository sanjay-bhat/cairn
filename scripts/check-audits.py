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
    # A row is one phase or a span of them ("9–13"); either way, every phase in it is done.
    done = []
    for first, last, cell in re.findall(r"^\| \**(\d+)(?:\s*[–-]\s*(\d+))?\** \| (.*?) \|", readme, flags=re.M):
        if "✅" in cell:
            done += range(int(first), int(last or first) + 1)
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
                    where = os.path.relpath(security, root)
                    # A finding is a row of the table. One written as a heading can't be read
                    # for its status, so a severe one there is refused outright.
                    # Recognised by its ID, as the template numbers findings ("4-1"): a heading
                    # with one is a finding outside the table, whatever else it says.
                    if re.match(rf"^#+\s.*\b{n}-\d+\b", line):
                        found.append(f"{where}: a finding is a heading, not a row of the Findings table: {line.strip()}")
                        continue
                    # Cells read without Markdown's emphasis and without case, so `**High**`
                    # or `open` can't slip past; the severity is the cell's first word ("High
                    # (was Critical)" is High). A Critical or High finding is done only when
                    # its status names the commit that fixed it: "Accepted" is for Low and
                    # Info, and nothing is deferred.
                    cells = [re.sub(r"[*_`]", "", c).strip().lower() for c in line.strip().strip("|").split("|")]
                    if len(cells) < 5 or not cells[1]:
                        continue
                    severity = cells[1].split()[0]
                    if severity in ("critical", "high") and not re.match(r"^fixed in [0-9a-f]{7,40}\b", cells[-1]):
                        found.append(f"{where}: {cells[0]} is {severity} and not fixed in a named commit ({cells[-1]})")
    return found


def self_test():
    """The check against made-up repositories: what must fail fails, and what may pass passes."""
    import shutil
    import tempfile

    def verdict(readme_rows, security=None, readiness="**Score: 31 / 100** (band)\n\n## Goals\n"):
        root = tempfile.mkdtemp(prefix="cairn-check-audits-")
        try:
            os.makedirs(os.path.join(root, "docs", "audits"))
            with open(os.path.join(root, "README.md"), "w", encoding="utf-8") as f:
                f.write("| Phase | | Done when |\n|---|---|---|\n" + "".join(readme_rows))
            for n in (4, 9):
                if security is not None:
                    with open(os.path.join(root, "docs", "audits", f"phase-{n}-security.md"), "w", encoding="utf-8") as f:
                        f.write("| ID | Severity | Where | What | Status |\n|---|---|---|---|---|\n" + security)
                with open(os.path.join(root, "docs", "audits", f"phase-{n}-readiness.md"), "w", encoding="utf-8") as f:
                    f.write(readiness)
            return problems(root)
        finally:
            shutil.rmtree(root, ignore_errors=True)

    four = "| 4 | Runs everywhere ✅ | x |\n"
    fine = "| 4-1 | High | x | y | Fixed in abc1234 |\n| 4-2 | Medium | x | y | Open |\n"
    assert verdict([four], fine) == [], "a fixed High and an open Medium are fine"
    assert verdict(["| 4 | Runs everywhere ← now | x |\n"]) == [], "a phase not done needs nothing yet"
    assert verdict([four]), "a done phase with no security audit fails"
    bad = ("Open", "**Open**", "open", "Accepted: later", "Deferred to Phase 6", "Fixed? No, still open", "Fixed in a later phase")
    for status in bad:
        for severity in ("High", "**Critical**", "critical", "High (was Critical)"):
            assert verdict([four], f"| 4-1 | {severity} | x | y | {status} |\n"), f"{severity} {status} must fail"
    assert verdict([four], fine, readiness="**Score: 31 / 100**\n"), "a readiness score with no Goals fails"
    assert verdict([four], fine, readiness="## Goals\n"), "a readiness report with no score fails"
    assert verdict(["| 9–13 | After v0.1 ✅ | x |\n"], None), "a span of phases marked done needs its reports"
    assert verdict([four], fine + "\n### 4-4 (Critical)\nStill being looked at.\n"), "a severe finding as a heading fails"
    for heading in ("### 4-5: High", "### 4-4 High", "### Finding 4-4, severity Critical"):
        assert verdict([four], fine + f"\n{heading}\n"), f"{heading!r} is a finding outside the table"
    for heading in ("## High-level summary", "### Critical path", "## What was found: highlights",
                    "## Scope: critical paths reviewed", "## Results (high level)"):
        assert verdict([four], fine + f"\n{heading}\n") == [], f"{heading!r} is an ordinary heading"
    assert verdict([four], "| 4-1 | High | x | y | Fixed in 6faea03, test t |\n") == [], "fixed in a named commit passes"
    print("ok: check-audits.py fails what it should and passes what it should")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    ap.add_argument("--self-test", action="store_true", help="test this check against made-up repositories")
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    found = problems(args.root)
    if found:
        print("\n".join(found))
        print("\nSee docs/audits/README.md: a phase from 4 on isn't done until both reports exist and no Critical or High finding is open.")
        sys.exit(1)
    print("ok: every finished phase from 4 on has its security audit and readiness score")


if __name__ == "__main__":
    main()
