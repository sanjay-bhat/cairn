#!/usr/bin/env python3
"""The home page's word budget (decision 0058): counts the visible words of the built page,
section by section, and fails when one is over.

Counted: the words a visitor reads without clicking. Not counted: code (`pre`, `code`),
scripts and styles, drawings (`svg`), tabs and buttons, tables, anything `hidden`, what a
closed `<details>` holds (its `<summary>` is counted), a demo's own chrome (`.panehead`,
`.edplay`), and what stands in for a drawing without scripts (`data-fallback`). The top
navigation isn't the page's prose either, and `·` or `→` on their own aren't words.

    python3 scripts/check-words.py target/site/index.html
"""
import sys
from html.parser import HTMLParser

# What each part may hold, in visible words.
BUDGETS = {"hero": 45, "section": 40, "register": 40, "footer": 30, "page": 350}

SKIP = {"script", "style", "svg", "pre", "code", "textarea", "button", "table", "nav", "select", "noscript"}
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}


class Counter(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.stack = []  # (tag, skipped, part)
        self.counts = {}
        self.part = None

    def skipping(self):
        return any(s for _, s, _ in self.stack)

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        classes = (a.get("class") or "").split()
        part = None
        if tag == "section" and "hero" in classes:
            part = "hero"
        elif tag == "section" and "block" in classes:
            part = f"section #{a.get('id', '?')}"
        elif tag == "aside" and a.get("id") == "register":
            part = "register"
        elif tag == "footer":
            part = "footer"
        skip = (tag in SKIP or "hidden" in a or "data-fallback" in a or a.get("role") == "tablist"
                or a.get("aria-hidden") == "true" or "panehead" in classes or "edplay" in classes)
        # Inside a closed <details>, only the <summary> shows.
        parent = self.stack[-1] if self.stack else None
        if parent and parent[0] == "details-closed" and tag != "summary":
            skip = True
        name = "details-closed" if tag == "details" and "open" not in a else tag
        if tag in VOID:
            return
        self.stack.append((name, skip, part))
        if part:
            self.part = part
            self.counts.setdefault(part, 0)

    def handle_endtag(self, tag):
        while self.stack:
            name, _, part = self.stack.pop()
            if part:
                self.part = next((p for _, _, p in reversed(self.stack) if p), None)
            if name == tag or (tag == "details" and name == "details-closed"):
                break

    def handle_data(self, data):
        if self.part and not self.skipping():
            self.counts[self.part] += sum(1 for w in data.split() if any(ch.isalnum() for ch in w))


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else "target/site/index.html"
    c = Counter()
    c.feed(open(path, encoding="utf-8").read())
    over = []
    total = 0
    for part, n in c.counts.items():
        total += n
        kind = part.split()[0]
        limit = BUDGETS[kind]
        mark = "over" if n > limit else "ok"
        print(f"  {part:<22} {n:>4} of {limit:>3} words  {mark}")
        if n > limit:
            over.append(part)
    print(f"  {'the whole page':<22} {total:>4} of {BUDGETS['page']:>3} words  {'over' if total > BUDGETS['page'] else 'ok'}")
    if total > BUDGETS["page"]:
        over.append("the whole page")
    if over:
        sys.exit(f"over its word budget (decision 0058): {', '.join(over)}. Cut words, or put the detail behind a click.")


if __name__ == "__main__":
    main()
