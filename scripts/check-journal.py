#!/usr/bin/env python3
"""Fails when the compiler, the spec or the decision records changed and the journal didn't.

    python3 scripts/check-journal.py [base]

The History pages on the site are made from `docs/history/journal.md` and the decision
records every time `main` changes, so they are only as current as the journal. This holds
the journal to the work: the commits since `base` (by default, since this branch left
`origin/main`; on `main` itself, the last merge) that touch `crates/`, `spec/` or
`docs/decisions/` have to come with at least one new line in the journal.

A commit that has nothing worth an entry (a typo, a rename, a dependency bump) says so
with a line in its message:

    no-journal: only renames a private function

and isn't counted. `scripts/check.sh` and CI run this.
"""

import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
JOURNAL = "docs/history/journal.md"
WATCHED = ("crates/", "spec/", "docs/decisions/")
OPT_OUT = "no-journal"


def git(*args):
    r = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    return r.returncode, r.stdout.strip()


def find_base():
    """Where this work left `main`; on `main` itself, the commit before the last merge."""
    code, head = git("rev-parse", "HEAD")
    if code:
        return None, "this isn't a git checkout"
    for name in ("origin/main", "main"):
        code, base = git("merge-base", name, "HEAD")
        if code == 0 and base:
            if base != head:
                return base, ""
            # Nothing since `main`. On `main` itself that means a merge just landed: look at
            # what it brought. On a branch that hasn't a commit of its own yet, there is
            # nothing to look at.
            _, branch = git("branch", "--show-current")
            if (os.environ.get("GITHUB_REF_NAME") or branch) != "main":
                return head, ""
            code, parent = git("rev-parse", "--verify", "--quiet", "HEAD^1")
            return (parent, "") if code == 0 and parent else (None, "there is no commit before this one")
    return None, "there is no `main` or `origin/main` to compare with (a shallow clone?)"


def main():
    base, why = (sys.argv[1], "") if len(sys.argv) > 1 else find_base()
    if base is None:
        # CI must not pass by not looking: its job fetches the whole history.
        if os.environ.get("CI"):
            sys.exit(f"check-journal: can't find what to compare with: {why}")
        print(f"skipped: {why}")
        return

    code, log = git("log", "--no-merges", "--format=%H", f"{base}..HEAD")
    if code:
        sys.exit(f"check-journal: `git log {base}..HEAD` failed")
    needing, skipped = [], 0
    for commit in filter(None, log.splitlines()):
        _, message = git("show", "-s", "--format=%B", commit)
        _, names = git("show", "--format=", "--name-only", commit)
        touched = [n for n in names.splitlines() if n.startswith(WATCHED)]
        if not touched:
            continue
        if any(line.strip().lower().startswith(OPT_OUT) for line in message.splitlines()):
            skipped += 1
            continue
        _, subject = git("show", "-s", "--format=%h %s", commit)
        needing.append((subject, touched))

    _, stat = git("diff", "--numstat", f"{base}..HEAD", "--", JOURNAL)
    added = int(stat.split()[0]) if stat and stat.split()[0].isdigit() else 0
    # Work that isn't committed yet counts too: the journal is written as the work happens.
    _, working = git("diff", "--numstat", "HEAD", "--", JOURNAL)
    added += int(working.split()[0]) if working and working.split()[0].isdigit() else 0
    code, untracked = git("ls-files", "--others", "--exclude-standard", "--", JOURNAL)
    if untracked:
        added += 1

    if needing and not added:
        print(f"The journal ({JOURNAL}) has no new entry, and these commits change the compiler, the spec or the decisions:\n")
        for subject, touched in needing[:20]:
            print(f"  {subject}\n      {touched[0]}" + (f" and {len(touched) - 1} more" if len(touched) > 1 else ""))
        if len(needing) > 20:
            print(f"  and {len(needing) - 20} more commits")
        print(f"\nAdd an entry (`## YYYY-MM-DD: what happened`, then what was attempted, what happened and what was\n"
              f"decided), or, for a change with nothing worth recording, put a `{OPT_OUT}: why` line in its commit message.")
        sys.exit(1)
    print(f"ok: {len(needing)} commits change the compiler, the spec or the decisions"
          + (f" ({skipped} more say {OPT_OUT})" if skipped else "")
          + (f"; the journal has {added} new lines" if needing else "; no entry needed"))


if __name__ == "__main__":
    main()
