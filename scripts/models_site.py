"""The page of how well models write Cairn (/bench/models/): milestone 9's results.

`scripts/bench-models.mjs` writes one results file per model into a folder for each run,
`bench/models/results/<run>/`. This reads the newest run's files, `bench/models/models.json`
for the models' names and `docs/errors.md` for what each error code means, and fills the
placeholders of `site/bench/models/index.html`. Every number, name and claim about the
models comes from those files: the results change, the page follows. The template holds only
what doesn't depend on a run (how the harness works). `scripts/build-site.py` calls
`write_models`.
"""

import glob
import html
import json
import os
import re
import statistics
import sys
from urllib.parse import urlparse

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RESULTS = "bench/models/results"
TEMPLATE = "site/bench/models/index.html"
REPO = "https://github.com/sanjay-bhat/cairn"

# What a round's outcome means, for a reader. The harness's own words for them are in
# bench/models/README.md.
OUTCOMES = {
    "doesnt-compile": "didn't compile",
    "tests-dont-compile": "compiled, but the hidden tests couldn't use it",
    "tests-fail": "compiled, but failed hidden tests",
    "needs-later-phase": "valid Cairn the compiler can't build yet",
    "tampers": "declared something the tests use",
    "no-code": "had no code in it",
    "harness-error": "the harness broke",
}
CONDITIONS = [("plain", "on its own"), ("mcp", "with the compiler")]
DIFFICULTIES = ["easy", "medium", "hard"]


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return f.read()


def esc(s):
    return html.escape(str(s), quote=True)


def ticks(s):
    """`code` in a sentence."""
    return re.sub(r"`([^`]+)`", r"<code>\1</code>", esc(s))


def pct(part, whole):
    return f"{100 * part / whole:.0f}%" if whole else "–"


def money(d):
    return f"${d:.4f}" if d < 0.01 else f"${d:.3f}" if d < 1 else f"${d:.2f}"


def duration(s):
    return f"{s:.0f} s" if s < 90 else f"{s / 60:.1f} min"


def latest_run():
    """The newest run's folder name (runs are named so that they sort by date), or None."""
    base = os.path.join(ROOT, RESULTS)
    if not os.path.isdir(base):
        return None
    runs = sorted(d for d in os.listdir(base) if os.path.isdir(os.path.join(base, d)))
    return runs[-1] if runs else None


def meanings(limit=110):
    """Each error code's meaning, from docs/errors.md: its first sentence, and if that runs
    long, cut at a comma or colon where no `code` is left open."""
    found = {}
    for code, meaning in re.findall(r"^\| (C\d{4}) \| (.*?) \|", read("docs/errors.md"), flags=re.M):
        first = re.split(r"(?<=[^.])\. ", meaning, maxsplit=1)[0].rstrip(".")
        if len(first) > limit:
            for m in reversed(list(re.finditer(r"[,:;] ", first[:limit]))):
                if first[:m.start()].count("`") % 2 == 0:
                    first = first[:m.start()] + " …"
                    break
        found[code] = first
    return found


def spent(m):
    """Everything a model spent, failed attempts included: what they spent was spent."""
    return sum(a.get("dollars") or 0 for a in m["attempts"] + m["failed"])


def summarise(attempts):
    """What a set of attempts comes to. Attempts that ended in an error say nothing about
    the model (the harness tries them again), so they aren't counted."""
    done = [a for a in attempts if not a.get("error")]
    n = len(done)
    passed = [a for a in done if a["passedRound"]]
    return {
        "n": n,
        "first": sum(1 for a in done if a["passedRound"] == 1),
        "end": len(passed),
        "rounds": statistics.mean(a["passedRound"] for a in passed) if passed else 0,
        "dollars": sum(a.get("dollars") or 0 for a in done),
        "seconds": statistics.median(a["seconds"] for a in done) if done else 0,
        "tokens": sum(a["tokensIn"] + a["tokensOut"] for a in done) / n if n else 0,
        "tools": sum(a["toolCalls"] for a in done) / n if n else 0,
    }


def load(run):
    """The run's results, one entry per model, in the order models.json lists them."""
    catalog = {m["id"]: m for m in json.loads(read("bench/models/models.json"))["models"]}
    order = list(catalog)
    models = []
    for path in sorted(glob.glob(os.path.join(ROOT, RESULTS, run, "*.json"))):
        results = json.load(open(path, encoding="utf-8"))
        attempts = results["attempts"]
        if not attempts:
            continue
        mid = attempts[0]["model"]
        if any(a["model"] != mid for a in attempts):
            sys.exit(f"{path} holds more than one model's results: keep one model to a file")
        if mid not in catalog:
            sys.exit(f"{path} is for {mid}, which bench/models/models.json doesn't list")
        models.append({
            "id": mid,
            "info": catalog[mid],
            "run": results["run"],
            "attempts": attempts,
            "failed": results.get("failed", []),
        })
    models.sort(key=lambda m: order.index(m["id"]))
    return models


def given_up(models):
    """Attempts that ended in an error three times and were never judged, as the page names
    them. The latest error may still be among the attempts (the harness moves it aside on its
    next run), so both lists are counted."""
    lost = []
    for m in models:
        judged_keys = {(a["task"], a["condition"], a["repeat"]) for a in m["attempts"] if not a.get("error")}
        counts = {}
        for a in m["failed"] + [a for a in m["attempts"] if a.get("error")]:
            if a.get("stopped"):
                continue
            key = (a["task"], a["condition"], a["repeat"])
            counts[key] = counts.get(key, 0) + 1
        for key, n in counts.items():
            if n >= 3 and key not in judged_keys:
                lost.append(f"{m['info'].get('name', m['id'])}, {key[0]} ({key[1]}, run {key[2]})")
    return lost


def judged(models):
    """The models with at least one attempt judged, and the names of those without."""
    have = [m for m in models if summarise(m["attempts"])["n"]]
    none = [m["info"].get("name", m["id"]) for m in models if not summarise(m["attempts"])["n"]]
    return have, none


def write_models(data, out):
    """Writes /bench/models/index.html. With no results yet the page says so."""
    folder = os.path.join(out, "bench", "models")
    os.makedirs(folder, exist_ok=True)
    run = latest_run()
    models = load(run) if run else []
    fill = page_parts(models, run) if models else empty_parts()
    fill["compiler"] = esc(data["compiler"])
    fill["built"] = esc(data["built"])
    page = read(TEMPLATE)
    for key, value in fill.items():
        if "{{" + key + "}}" not in page:
            sys.exit(f"{TEMPLATE} has no {{{{{key}}}}} placeholder")
        page = page.replace("{{" + key + "}}", value)
    left = re.findall(r"\{\{\w+\}\}", page)
    if left:
        sys.exit(f"{TEMPLATE} has placeholders nothing fills: {left}")
    with open(os.path.join(folder, "index.html"), "w", encoding="utf-8") as f:
        f.write(page)
    data["models"] = {"run": run, "models": [{"id": m["id"], **summarise(m["attempts"])} for m in models]}


def empty_parts():
    nothing = '<section class="card"><p>No run has been recorded yet.</p></section>'
    keys = ("summary", "verdict", "bars", "byrun", "bydifficulty", "trips", "runinfo", "how")
    return {key: "" for key in keys} | {"table": nothing}


def catalog_others(run_infos):
    """Models listed in models.json that didn't run here, leaving out the offline stand-ins."""
    ran = {i["id"] for i in run_infos}
    listed = json.loads(read("bench/models/models.json"))["models"]
    return [m for m in listed if m["id"] not in ran and m.get("provider") != "fake"]


def page_parts(models, run):
    ran = [m["info"] for m in models]
    lost = given_up(models)
    models, unjudged = judged(models)
    if not models:
        return empty_parts()
    everything = [a for m in models for a in m["attempts"]]
    total = summarise(everything)
    total_spent = sum(spent(m) for m in models)
    tasks = sorted({a["task"] for a in everything})

    summary = (
        f'<div class="stat"><b>{len(models)}</b><span>models</span></div>'
        f'<div class="stat"><b>{len(tasks)}</b><span>tasks</span></div>'
        f'<div class="stat"><b>{total["n"]}</b><span>attempts, each a task with up to {esc(models[0]["run"]["rounds"])} tries</span></div>'
        f'<div class="stat"><b>{pct(total["first"], total["n"])}</b><span>right first time</span></div>'
        f'<div class="stat"><b>{money(total_spent)}</b><span>spent, as the harness recorded it</span></div>'
    )

    # The verdict follows the numbers: when nearly everything passes, the tasks are what
    # was measured, not the models.
    rate = total["first"] / total["n"] if total["n"] else 0
    if rate >= 0.9:
        verdict = (
            f"<p><b>The short version:</b> from a two-chapter primer, {pct(total['first'], total['n'])} of all answers "
            f"were right the first time and {pct(total['end'], total['n'])} in the end. Splendid for Cairn; "
            "useless as a leaderboard. When everyone aces the exam, the exam was the thing being tested, "
            "so the differences below are mostly cost and speed, and a gap of a task or two is noise. "
            "Harder tasks are next.</p>"
        )
    else:
        verdict = (
            f"<p><b>The short version:</b> {pct(total['first'], total['n'])} of all answers were right the first time, "
            f"and {pct(total['end'], total['n'])} in the end, after the compiler's feedback. "
            "A gap of a task or two between models is noise.</p>"
        )

    # Most right first time at the top; at a tie, the cheaper first.
    def rank(m):
        s = summarise(m["attempts"])
        return (-s["first"] / max(s["n"], 1), s["dollars"] / max(s["n"], 1))

    rows = ""
    for m in sorted(models, key=rank):
        info, s = m["info"], summarise(m["attempts"])
        cells = ""
        for cond, _ in CONDITIONS:
            c = summarise([a for a in m["attempts"] if a["condition"] == cond])
            cells += f'<td><b>{pct(c["first"], c["n"])}</b><small>{c["first"]} of {c["n"]}</small></td>'
        rows += (
            f'<tr><th scope="row"><b>{esc(info.get("name", m["id"]))}</b>'
            f'<small>{esc(info.get("maker", ""))} · served by {esc(info.get("host", ""))}</small></th>'
            f'{cells}'
            f'<td><b>{pct(s["end"], s["n"])}</b><small>{s["end"]} of {s["n"]}</small></td>'
            f'<td>{money(s["dollars"] / s["n"])}</td>'
            f'<td>{duration(s["seconds"])}</td></tr>'
        )
    table = (
        '<div class="tablewrap" tabindex="0" role="region" aria-label="Results by model"><table>'
        '<thead><tr><th scope="col">Model</th>'
        '<th scope="col">Right first time,<br>on its own</th>'
        '<th scope="col">Right first time,<br>with the compiler</th>'
        '<th scope="col">Right in the end</th>'
        '<th scope="col">Cost a task</th>'
        '<th scope="col">Time a task</th></tr></thead>'
        f"<tbody>{rows}</tbody></table></div>"
    )

    # Cost of a right answer: the one measure where the models are far apart.
    per = []
    for m in models:
        s = summarise(m["attempts"])
        if s["end"]:
            per.append((m, spent(m) / s["end"]))
    per.sort(key=lambda x: x[1])
    longest = max((d for _, d in per), default=1) or 1
    bars = "".join(
        f'<div class="row" title="{esc(m["info"].get("name", m["id"]))}: {money(d)} for each right answer">'
        f'<span class="who">{esc(m["info"].get("name", m["id"]))}</span><span class="ms">{money(d)}</span>'
        f'<span class="track"><span class="fill" style="width:{100 * d / longest:.1f}%"></span></span></div>'
        for m, d in per
    )
    bars = f'<div class="bars" role="group" aria-label="Cost of each right answer, by model">{bars}</div>'

    # Run to run: the same model, the same tasks, asked again.
    byrun = ""
    for m in models:
        repeats = sorted({a["repeat"] for a in m["attempts"]}, key=str)
        if len(repeats) < 2:
            continue
        parts = []
        for r in repeats:
            s = summarise([a for a in m["attempts"] if a["repeat"] == r])
            parts.append(f"run {esc(r)}: {pct(s['first'], s['n'])} right first time ({s['first']} of {s['n']})")
        byrun += f'<li><b>{esc(m["info"].get("name", m["id"]))}</b>: {"; ".join(parts)}.</li>'
    one = [esc(m["info"].get("name", m["id"])) for m in models if len({a["repeat"] for a in m["attempts"]}) < 2]
    if byrun:
        byrun = f"<ul>{byrun}</ul>"
    if one:
        byrun += f"<p>Asked once so far: {', '.join(one)}.</p>"

    bydifficulty = ""
    for d in DIFFICULTIES:
        s = summarise([a for a in everything if a.get("difficulty") == d])
        if s["n"]:
            count = len({a["task"] for a in everything if a.get("difficulty") == d})
            bydifficulty += (f'<div class="stat"><b>{pct(s["first"], s["n"])}</b>'
                             f'<span>{d}: {count} tasks, {s["n"]} attempts</span></div>')

    # Where models tripped: every round that didn't pass, by outcome, and the error codes.
    outcomes, codes = {}, {}
    for a in everything:
        for r in a["rounds"]:
            if r["outcome"] == "passed":
                continue
            outcomes[r["outcome"]] = outcomes.get(r["outcome"], 0) + 1
            for code in set(r.get("errors", [])):
                codes[code] = codes.get(code, 0) + 1
    rounds = sum(len(a["rounds"]) for a in everything)
    if outcomes:
        said = meanings()
        trips = (f"<p>Of {rounds} answers written (first tries and later tries alike), "
                 f"{sum(outcomes.values())} didn't pass:</p><ul>")
        for outcome, n in sorted(outcomes.items(), key=lambda x: -x[1]):
            trips += f"<li><b>{n}</b> {esc(OUTCOMES.get(outcome, outcome))}</li>"
        trips += "</ul>"
        if codes:
            trips += '<div class="tablewrap"><table class="codes"><thead><tr><th scope="col">Error</th><th scope="col">What it means</th><th scope="col">Answers</th></tr></thead><tbody>'
            for code, n in sorted(codes.items(), key=lambda x: (-x[1], x[0])):
                trips += (f'<tr><td><a href="{REPO}/blob/main/docs/errors.md"><code>{esc(code)}</code></a></td>'
                          f"<td>{ticks(said.get(code, 'not in docs/errors.md'))}</td><td>{n}</td></tr>")
            trips += "</tbody></table></div>"
    else:
        trips = "<p>Nothing to show: every answer passed.</p>"

    infos = [m["info"] for m in models]
    gave_up = esc("; ".join(sorted(lost)))
    bases = sorted({urlparse(i.get("base", "")).hostname or i.get("provider", "") for i in infos})
    hosts = ", ".join(sorted({f'{esc(i.get("name", ""))} on {esc(i.get("host", "?"))}' for i in infos}))
    paid = [i for i in infos if i.get("provider") == "openai"]
    routed = bool(paid) and all(i.get("route", {}).get("allow_fallbacks") is False for i in paid)
    how = (
        f"<li><b>The hosts.</b> Through {esc(', '.join(bases))}: {hosts}."
        + (" Each was sent to that one host with no fallback, so no model got a cheaper, shrunken copy of itself partway through." if routed else "")
        + " A host that broke mid-answer had that attempt run again, up to three times; it isn't counted against the model."
        + (f" Left out after ending in an error three times: {gave_up}." if gave_up else "")
        + "</li>"
    )
    open_weights = all(i.get("weights") == "open" for i in infos)
    others = [esc(i.get("name", i["id"])) for i in catalog_others(ran)]
    how += (
        "<li><b>Who isn't here.</b> "
        + ("Every model here is one anyone can download. " if open_weights else "")
        + (f"Listed but not run yet: {', '.join(others)}. " if others else "")
        + (f"No attempt was judged for {', '.join(esc(n) for n in unjudged)}. " if unjudged else "")
        + "</li>"
    )
    starts = sorted(m["run"]["started"][:10] for m in models)
    commits = sorted({m["run"].get("commit") for m in models if m["run"].get("commit")})
    primers = sorted({m["run"]["primer"] for m in models})
    links = ", ".join('<a href="%s/commit/%s">%s</a>' % (REPO, esc(c), esc(c)) for c in commits)
    runinfo = (
        f"Run <code>{esc(run)}</code>, started {esc(starts[0])}"
        + (f" to {esc(starts[-1])}" if starts[-1] != starts[0] else "")
        + f"; up to {esc(models[0]['run']['rounds'])} tries an answer; primer <code>{esc(', '.join(primers))}</code>"
        + (f"; results files begun at {links}" if commits else "")
        + ". "
    )
    return {
        "summary": summary,
        "verdict": verdict,
        "table": table,
        "bars": bars,
        "byrun": byrun,
        "bydifficulty": bydifficulty,
        "trips": trips,
        "runinfo": runinfo,
        "how": how,
    }
