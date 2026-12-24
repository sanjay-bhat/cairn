#!/usr/bin/env python3
"""Every `cairn` code block in the README, the spec, the guide and the model benchmark's primer is
checked with `cairn check` (decision 0074, from research J-9): a stale example teaches
every model that reads it the wrong thing.

A block checks as written, with `...` read as `todo();`. An HTML comment just above it can
say otherwise:

    <!-- prelude: record Order(string Id, long Cents); -->   code put before it, unseen
    <!-- expect: C0204 -->                                  it shows that error, and must
    <!-- unchecked: Phase 6's `Llm`, not built yet -->        it can't check yet, and why

A table can be checked too, each row's last column by itself: the `code` in it, as one
program, which is how `docs/language.md` keeps "you would write, Cairn writes" true.

    <!-- rows: record Trip(string City); -->                 just above the table; the code
                                                            is put before every row's

A block marked `unchecked` that checks fails this script, so the marker comes off: the list
can only shrink. A block meant as text is fenced as `text`, not `cairn`.

    python3 scripts/check-spec-code.py [path/to/cairn]
"""
import glob
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FILES = sorted(glob.glob(os.path.join(ROOT, "spec", "*.md"))) + [
    os.path.join(ROOT, "README.md"),
    os.path.join(ROOT, "docs", "guide.md"),
    os.path.join(ROOT, "docs", "language.md"),
    os.path.join(ROOT, "bench", "models", "primer.md"),
]
BLOCK = re.compile(r"((?:^<!-- (?:prelude|expect|unchecked):.*?-->\n)*)^```cairn\n(.*?)^```", re.S | re.M)
ROWS = re.compile(r"^<!-- rows:(.*?)-->\n((?:^\|[^\n]*\n)+)", re.S | re.M)
MARK = re.compile(r"<!-- (prelude|expect|unchecked):(.*?)-->", re.S)


def said_of(cairn, tmp, name, code):
    """What `cairn check` says of `code`: its exit code, the errors' codes and its words."""
    src = os.path.join(tmp, f"{name}.crn")
    with open(src, "w", encoding="utf-8") as f:
        f.write(code)
    r = subprocess.run([cairn, "check", src], capture_output=True, text=True)
    said = r.stdout + r.stderr
    return r.returncode, re.findall(r"error\[(C\d{4})\]", said), said


def main():
    cairn = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target", "debug", "cairn")
    if not os.path.exists(cairn):
        sys.exit(f"check-spec-code: no compiler at {cairn}; build it first")
    failures, counts = [], {"checked": 0, "expected": 0, "unchecked": 0, "rows": 0}
    with tempfile.TemporaryDirectory() as tmp:
        for path in FILES:
            if not os.path.exists(path):
                continue
            text = open(path, encoding="utf-8").read()
            rel = os.path.relpath(path, ROOT)
            for i, m in enumerate(BLOCK.finditer(text)):
                line = text.count("\n", 0, m.start(2))
                marks = MARK.findall(m.group(1))
                prelude = "\n".join(v.strip() for k, v in marks if k == "prelude")
                expect = [v.strip() for k, v in marks if k == "expect"]
                unchecked = [v.strip() for k, v in marks if k == "unchecked"]
                code = re.sub(r"(?<![.\w])\.\.\.(?![.\w])", "todo();", m.group(2))
                failed, codes, said = said_of(cairn, tmp, f"block{i}", (prelude + "\n" if prelude else "") + code)
                where = f"{rel}:{line}"
                if unchecked:
                    counts["unchecked"] += 1
                    if failed == 0:
                        failures.append(f"{where}: checks now; take off its `unchecked` marker")
                elif expect:
                    counts["expected"] += 1
                    if codes[:1] != expect[:1]:
                        failures.append(f"{where}: should show {expect[0]}, and shows {codes[:1] or 'no error'}")
                else:
                    counts["checked"] += 1
                    if failed != 0:
                        first = next((l for l in said.splitlines() if l.startswith("error")), said.strip()[:200])
                        failures.append(f"{where}: {first}")
            for m in ROWS.finditer(text):
                start = text.count("\n", 0, m.start(2)) + 1
                # The heading and the line under it aren't rows.
                for i, row in enumerate(m.group(2).splitlines()[2:]):
                    cell = re.split(r"(?<!\\)\|", row.strip().rstrip("|"))[-1].replace("\\|", "|")
                    # The spans that are whole programs: a type or a word named in passing isn't.
                    code = "\n".join(c for c in re.findall(r"`([^`]+)`", cell) if c.rstrip().endswith((";", "}")))
                    where = f"{rel}:{start + 2 + i}"
                    if not code:
                        failures.append(f"{where}: this row has no Cairn to check")
                        continue
                    counts["rows"] += 1
                    failed, _, said = said_of(cairn, tmp, f"row{start}-{i}", m.group(1).strip() + "\n" + code)
                    if failed != 0:
                        first = next((l for l in said.splitlines() if l.startswith("error")), said.strip()[:200])
                        failures.append(f"{where}: {first}")
    if failures:
        print("These code blocks don't check:\n")
        for f in failures:
            print(f"  {f}")
        print("\nFix the example, or mark it just above its fence: `<!-- prelude: ... -->` for the names it")
        print("assumes, `<!-- expect: C0204 -->` for an error it shows, or `<!-- unchecked: why -->`.")
        sys.exit(1)
    print(f"ok: {counts['checked']} code blocks and {counts['rows']} table rows check, {counts['expected']} show the error they say, "
          f"{counts['unchecked']} marked unchecked")


if __name__ == "__main__":
    main()
