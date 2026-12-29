#!/usr/bin/env python3
"""The release that the pages tell people to install is the newest one, or the one after it.

    python3 scripts/check-install-version.py            # the tags of this checkout
    python3 scripts/check-install-version.py --remote   # the tags on GitHub, for CI's shallow checkout

README.md named v0.1.3 until v0.1.9 was out, and three published holes were in it; the Action's page named v0.0.68, which
is older still. Naming the next version is right in the pull request that releases it: that text reaches `main` in the
merge that makes the release.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
V = r"v(\d+)\.(\d+)\.(\d+)"
# How each page says which one to have. A version it names for another reason, such as when something changed, isn't one.
PAGES = {
    "README.md": re.compile(r"cargo install [^\n`]*--tag " + V),
    "action/README.md": re.compile(r"(?:cairn/action@|`@|such as `)" + V),
    "action/action.yml": re.compile(r"such as `?" + V),
}
TAG = re.compile(r"(?:^|refs/tags/)" + V + "$", re.M)


def wrong(page, text, tags):
    """What is wrong with the versions `page` names in `text`, given the tags there are; nothing when it is right."""
    released = [tuple(map(int, t)) for t in TAG.findall(tags)]
    if not released:
        return ["there are no release tags to compare with"]
    a, b, c = newest = max(released)
    fine = {newest, (a, b, c + 1), (a, b + 1, 0), (a + 1, 0, 0)}
    named = [tuple(map(int, n)) for n in PAGES[page].findall(text)]
    if not named:
        return [f"{page} no longer says which release to have as it did: change this check with it"]
    say = lambda v: "v" + ".".join(map(str, v))
    return [f"{page} tells people to have {say(v)}, and the newest release is {say(newest)}" for v in named if v not in fine]


def main():
    line = "cargo install --locked --git https://example.test/x --tag v0.1.{} cairn"
    action = "- uses: x/cairn/action@v0.1.{0}   # it\nsuch as `v0.1.{0}`, or `latest`. Pinned (`@v0.1.{0}`). Up to v0.0.67 it was not"
    tags = "v0.0.9\nv0.1.9\nv0.1.10\nnot-a-version\n"
    for page, form in [("README.md", line), ("action/README.md", action), ("action/action.yml", "such as v0.1.{}, or")]:
        assert not wrong(page, form.format(10), tags) and not wrong(page, form.format(11), tags), "the newest and the next are right"
        assert wrong(page, form.format(9), tags) and wrong(page, form.format(12), tags) and wrong(page, "nothing", tags) and wrong(page, form.format(1), "")
    assert len(wrong("action/README.md", action.format(9), tags)) == 3
    git = ["git", "ls-remote", "--tags", "--refs", "origin", "v*"] if "--remote" in sys.argv else ["git", "tag", "--list", "v*"]
    there = subprocess.run(git, cwd=ROOT, capture_output=True, text=True, check=True).stdout
    found = [w for page in PAGES for w in wrong(page, (ROOT / page).read_text(encoding="utf-8"), there)]
    for f in found:
        print(f"error: {f}", file=sys.stderr)
    if not found:
        print(f"{', '.join(PAGES)}: the newest release")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
