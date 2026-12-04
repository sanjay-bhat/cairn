#!/usr/bin/env python3
"""Tests scripts/models_site.py, which draws /bench/models/ from the model benchmark's
results: against a crafted run in a scratch copy of the files it reads, a model whose every
attempt ended in an error doesn't break the page, and text from a results file can't add
markup to it.

Usage: python3 scripts/test-models-site.py   (in scripts/check.sh and CI)
"""

import json
import os
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import models_site  # noqa: E402

REAL = models_site.ROOT
EVIL = '<img src=x onerror=alert(1)>'


def attempt(model, task, **extra):
    base = {"model": model, "task": task, "difficulty": "easy", "condition": "plain", "repeat": 1,
            "passedRound": 1, "rounds": [{"outcome": "passed"}], "dollars": 0.01, "seconds": 3,
            "tokensIn": 100, "tokensOut": 50, "toolCalls": 0}
    base.update(extra)
    return base


def main():
    root = tempfile.mkdtemp(prefix="cairn-models-site-")
    out = tempfile.mkdtemp(prefix="cairn-models-site-out-")
    try:
        for path in ("site/bench/models/index.html", "bench/models/models.json", "docs/errors.md"):
            os.makedirs(os.path.join(root, os.path.dirname(path)), exist_ok=True)
            shutil.copy(os.path.join(REAL, path), os.path.join(root, path))
        run = os.path.join(root, "bench/models/results/9999-01")
        os.makedirs(run)
        header = {"started": "9999-01-01T00:00:00Z", "cairn": "cairn 0.0.0", "primer": "x", "rounds": 4}
        # Every attempt of this model ended in an error: nothing judged.
        with open(os.path.join(run, "glm.json"), "w") as f:
            json.dump({"run": header, "attempts": [attempt("glm", "001", error="host down", rounds=[], passedRound=None)]}, f)
        # Markup where the harness only ever writes codes and numbers.
        bad = attempt("kimi", "002", passedRound=None, repeat=EVIL,
                      rounds=[{"outcome": "doesnt-compile", "errors": [EVIL]}])
        # Two errors set aside, and the third still among the attempts, as a run leaves it.
        erred = lambda: attempt("kimi", "003", passedRound=None, rounds=[], error="host down")
        with open(os.path.join(run, "kimi.json"), "w") as f:
            json.dump({"run": dict(header, rounds=EVIL), "attempts": [attempt("kimi", "001"), bad, erred()],
                       "failed": [erred(), erred()]}, f)
        models_site.ROOT = root
        data = {"compiler": "cairn 0.0.0", "built": "today"}
        models_site.write_models(data, out)
        with open(os.path.join(out, "bench/models/index.html"), encoding="utf-8") as f:
            page = f.read()
        assert EVIL not in page, "markup from a results file reached the page"
        assert "&lt;img src=x" in page, "the escaped text should still be shown"
        assert "No attempt was judged for GLM-5.4" in page, "a model with nothing judged should be named as such"
        listed = page.split("Listed but not run yet:", 1)[1].split(".", 1)[0] if "Listed but not run yet:" in page else ""
        assert "GLM-5.4" not in listed, "a model that ran, though nothing was judged, isn't 'not run yet'"
        assert "Left out after ending in an error three times: Kimi K3.1 Pro, 003 (plain, run 1)" in page, \
            "an attempt that erred three times is named, the third still among the attempts"
        print("ok: a model with nothing judged, an attempt that erred three times, and markup in a results file are handled")
    finally:
        models_site.ROOT = REAL
        shutil.rmtree(root, ignore_errors=True)
        shutil.rmtree(out, ignore_errors=True)


if __name__ == "__main__":
    main()
