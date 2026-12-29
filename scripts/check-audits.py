#!/usr/bin/env python3
"""Every phase from Phase 4 on ends with a security audit and a readiness score
(docs/audits/README.md). Fails when README.md's roadmap marks such a phase as done (✅) and:

- docs/audits/phase-N-security.md or docs/audits/phase-N-readiness.md is missing;
- the readiness report has no `**Score: NN / 100**` line, or no `## Goals` section;
- the security audit lists a Critical or High finding that is still Open;
- a proposal in docs/research/README.md that was to be validated by that phase still says
  "To validate".

And, whatever is done, when SECURITY.md calls an older security audit the newest one.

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
    # Research kept in docs/research has a row for each thing it proposed, and each row
    # says by the end of which phase it has to have a verdict (docs/research/README.md).
    research = os.path.join(root, "docs", "research", "README.md")
    if os.path.exists(research):
        with open(research, encoding="utf-8") as f:
            for line in f:
                cells = [c.strip() for c in line.strip().strip("|").split("|")]
                by = re.match(r"^Phase (\d+)$", cells[2]) if len(cells) >= 4 else None
                if by and int(by.group(1)) in done and cells[3].lower().startswith("to validate"):
                    found.append(
                        f"docs/research/README.md: {cells[0]} was to be validated by the end of Phase {by.group(1)}, which is marked done"
                    )
    # SECURITY.md sends people to the newest audit, and went on naming Phase 6's when Phase 7's
    # was in.
    policy, audits = os.path.join(root, "SECURITY.md"), os.path.join(root, "docs", "audits")
    there = [int(m.group(1)) for m in (re.match(r"^phase-(\d+)-security\.md$", f) for f in os.listdir(audits)) if m]
    if os.path.exists(policy) and there:
        with open(policy, encoding="utf-8") as f:
            named = re.search(r"^The newest security audit is \[docs/audits/phase-(\d+)-security\.md\]\(docs/audits/phase-\1-security\.md\)", f.read(), flags=re.M)
        if named is None or int(named.group(1)) != max(there):
            found.append(f"SECURITY.md doesn't name docs/audits/phase-{max(there)}-security.md as the newest security audit")
    return found


def self_test():
    """The check against made-up repositories: what must fail fails, and what may pass passes."""
    import shutil
    import tempfile

    def verdict(readme_rows, security=None, readiness="**Score: 31 / 100** (band)\n\n## Goals\n", research=None, policy=None):
        root = tempfile.mkdtemp(prefix="cairn-check-audits-")
        try:
            os.makedirs(os.path.join(root, "docs", "audits"))
            if research is not None:
                os.makedirs(os.path.join(root, "docs", "research"))
                with open(os.path.join(root, "docs", "research", "README.md"), "w", encoding="utf-8") as f:
                    f.write("| Id | Proposal | Validate by | Status |\n|---|---|---|---|\n" + research)
            with open(os.path.join(root, "README.md"), "w", encoding="utf-8") as f:
                f.write("| Phase | | Done when |\n|---|---|---|\n" + "".join(readme_rows))
            if policy is not None:
                with open(os.path.join(root, "SECURITY.md"), "w", encoding="utf-8") as f:
                    f.write(policy)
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
    # Research proposals owed a verdict by the end of a phase (docs/research/README.md).
    owed = "| A-S1 | x | Phase 4 | To validate |\n"
    assert verdict([four], fine, research=owed), "a proposal still to validate fails a done phase"
    assert verdict([four], fine, research="| A-S1 | x | Phase 4 | To validate (part adopted) |\n"), "so does one half decided"
    assert verdict(["| 4 | Runs everywhere ← now | x |\n"], research=owed) == [], "not before the phase is done"
    assert verdict([four], fine, research="| A-S1 | x | Phase 5 | To validate |\n") == [], "nor one owed by a later phase"
    for status in ("Adopted: 0045, item 1", "Declined: 0050", "Deferred: Phase 6's design round"):
        assert verdict([four], fine, research=f"| A-S1 | x | Done | {status} |\n") == [], f"{status!r} is a verdict"
    # SECURITY.md names the newest audit: of the two made here, Phase 9's.
    names = "# Security\n\nThe newest security audit is [docs/audits/phase-{0}-security.md](docs/audits/phase-{0}-security.md), with its findings.\n"
    assert verdict([four], fine, policy=names.format(9)) == [], "the newest audit named passes"
    assert verdict([four], fine, policy=names.format(4)), "an older one called the newest fails"
    assert verdict([four], fine, policy="# Security\n"), "none named fails"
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
        print("\nSee docs/audits/README.md: a phase from 4 on isn't done until both reports exist and no Critical or High finding is open, and docs/research/README.md: every proposal owed a verdict by that phase has one.")
        sys.exit(1)
    print("ok: every finished phase from 4 on has its security audit and readiness score")


if __name__ == "__main__":
    main()
