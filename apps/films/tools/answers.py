#!/usr/bin/env python3
"""Records the Rust version's answers as tests/answers.crn.

The Rust version (github.com/sanjay-bhat/film_recommendation_engine, src/recommend.rs,
with the JSON reader of its pull request 100) is run with `--id` on every eighth film,
twice, and a film whose answers differ between the two runs is left out and counted:
the Rust version walks hash sets, whose order changes from run to run.

    rustc -O <path>/recommend.rs -o target/films-rust
    python3 apps/films/tools/answers.py target/films-rust <folder with the two CSV files>
"""
import subprocess
import sys
from pathlib import Path

STEP = 8


def answers(rust: str, data: str, i: int) -> list[str]:
    out = subprocess.run(
        [rust, "--id", str(i), "--data-dir", data],
        capture_output=True, text=True, check=True,
    ).stdout
    titles = []
    for line in out.splitlines():
        line = line.strip()
        if line[:2].rstrip(".").isdigit() and ". " in line:
            rest = line.split(". ", 1)[1]
            titles.append(rest.rsplit(" (", 1)[0])
    return titles


def quote(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main() -> None:
    rust, data = sys.argv[1], sys.argv[2]
    # The Rust version prefers the expanded files and adds factors when it finds them: a
    # different recommender. The plain one reads the two TMDb 5000 files and nothing else.
    others = [f for f in ("movies_expanded.csv", "credits_expanded.csv", "item_factors.csv",
                          "genome_factors.csv", "plot_factors.csv") if (Path(data) / f).exists()]
    if others:
        sys.exit(f"{data} also has {', '.join(others)}: give a folder with only the two "
                 "TMDb 5000 files, or the answers are another recommender's")
    count = sum(1 for _ in open(Path(data) / "tmdb_5000_movies.csv", encoding="utf-8")) - 1
    cases, unstable = [], []
    for i in range(0, count, STEP):
        first, second = answers(rust, data, i), answers(rust, data, i)
        if first != second:
            unstable.append(i)
            continue
        cases.append((i, first))
    lines = [
        "// The Cairn recommender against the Rust version, film by film.",
        "// Made by tools/answers.py from the Rust version's own output: don't edit by hand.",
        f"// Every {STEP}th film: {len(cases)} of them. Left out, because the Rust version's",
        f"// answers for them changed between two runs: {len(unstable)}"
        + (f" ({', '.join(map(str, unstable))})." if unstable else "."),
        "",
        "/// Each film's place in the data, and the titles the Rust version recommends for it.",
        "let cases: List<(int, List<string>)> = [",
    ]
    for i, titles in cases:
        lines.append(f"    ({i}, [{', '.join(quote(t) for t in titles)}]),")
    lines += [
        "];",
        "",
        'test "the same five films as the Rust version, film by film" {',
        '    let films = (await Load("data/films.tsv")).Unwrap();',
        "    let idf = Idf(films);",
        "    foreach ((i, want) in cases) {",
        "        let got = Recommend(films, i, true, idf).Select(p => p.Title);",
        "        if (got != want) {",
        '            Assert.Fail($"{films[i].Title} (film {i}): the Rust version gives {want}, this gives {got}");',
        "        }",
        "    }",
        "}",
        "",
    ]
    out = Path(__file__).resolve().parent.parent / "tests" / "answers.crn"
    out.write_text("\n".join(lines), encoding="utf-8")
    print(f"{len(cases)} films recorded, {len(unstable)} left out as unstable")


main()
