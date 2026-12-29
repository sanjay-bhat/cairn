#!/usr/bin/env python3
"""The release that README.md tells people to build is the newest one, or the one after it.

    python3 scripts/check-install-version.py            # the tags of this checkout
    python3 scripts/check-install-version.py --remote   # the tags on GitHub, for CI's shallow checkout

README.md named v0.1.3 until v0.1.9 was out, and three published holes were in it. Naming the next version is right in
the pull request that releases it: that text reaches `main` in the merge that makes the release.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAMED = re.compile(r"cargo install [^\n`]*--tag v(\d+)\.(\d+)\.(\d+)")
TAG = re.compile(r"(?:^|refs/tags/)v(\d+)\.(\d+)\.(\d+)$", re.M)


def wrong(readme, tags):
    """What is wrong with the versions `readme` names, given the tags there are; nothing when it is right."""
    released = [tuple(map(int, t)) for t in TAG.findall(tags)]
    if not released:
        return ["there are no release tags to compare with"]
    a, b, c = newest = max(released)
    fine = {newest, (a, b, c + 1), (a, b + 1, 0), (a + 1, 0, 0)}
    named = [tuple(map(int, n)) for n in NAMED.findall(readme)]
    if not named:
        return ["README.md no longer says how to build a release with cargo: change this check with it"]
    say = lambda v: "v" + ".".join(map(str, v))
    return [f"README.md tells people to build {say(v)}, and the newest release is {say(newest)}" for v in named if v not in fine]


def main():
    line = "cargo install --locked --git https://example.test/x --tag v0.1.{} cairn"
    tags = "v0.0.9\nv0.1.9\nv0.1.10\nnot-a-version\n"
    assert not wrong(line.format(10), tags) and not wrong(line.format(11), tags), "the newest and the next are right"
    assert wrong(line.format(9), tags) and wrong(line.format(12), tags) and wrong("nothing", tags) and wrong(line.format(1), "")
    git = ["git", "ls-remote", "--tags", "--refs", "origin", "v*"] if "--remote" in sys.argv else ["git", "tag", "--list", "v*"]
    found = wrong((ROOT / "README.md").read_text(encoding="utf-8"), subprocess.run(git, cwd=ROOT, capture_output=True, text=True, check=True).stdout)
    for f in found:
        print(f"error: {f}", file=sys.stderr)
    if not found:
        print("README.md: installs the newest release")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
