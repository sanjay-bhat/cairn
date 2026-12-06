#!/usr/bin/env python3
"""Makes the compiler's table of emoji shortcodes (decision 0053) from GitHub's gemoji list.

    python3 -I scripts/emoji-table.py <gemoji's db/emoji.json>

Writes crates/cairn-compiler/src/syntax/emoji.rs: every alias, sorted, with its emoji.
gemoji is MIT-licensed; its notice is crates/cairn-compiler/src/syntax/EMOJI-LICENSE.
"""
import json
import re
import sys
from pathlib import Path

entries = json.load(open(sys.argv[1], encoding="utf-8"))
table = {}
for e in entries:
    for name in e["aliases"]:
        assert re.fullmatch(r"[a-z0-9_+\-]+", name), name
        assert name not in table, name
        table[name] = e["emoji"]


def rust(s: str) -> str:
    return "".join(c if c.isprintable() and c not in '"\\' else f"\\u{{{ord(c):x}}}" for c in s)


root = Path(__file__).resolve().parent.parent
out = root / "crates/cairn-compiler/src/syntax/emoji.rs"
lines = [
    "//! Emoji shortcodes, `\"\\:frog:\"` (decision 0053): GitHub's gemoji names, sorted, with their",
    "//! emojis. Made by `scripts/emoji-table.py`: don't edit by hand. gemoji's licence is",
    "//! `EMOJI-LICENSE` beside this file.",
    "",
    "/// Every name and its emoji, sorted by name.",
    "#[rustfmt::skip]",
    "pub const EMOJI: &[(&str, &str)] = &[",
]
for name in sorted(table):
    lines.append(f'    ("{name}", "{rust(table[name])}"),')
lines += [
    "];",
    "",
    "/// The emoji a shortcode's name stands for.",
    "pub fn lookup(name: &str) -> Option<&'static str> {",
    "    EMOJI",
    "        .binary_search_by(|(n, _)| n.cmp(&name))",
    "        .ok()",
    "        .map(|i| EMOJI[i].1)",
    "}",
    "",
]
out.write_text("\n".join(lines), encoding="utf-8")
print(f"{len(table)} names, {len(set(table.values()))} emojis -> {out.relative_to(root)}")
