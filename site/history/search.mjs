// The search on the History page: everything here runs in the visitor's browser, over an
// index that scripts/build-site.py writes when the site is built (search-index.json).
// Nothing is sent anywhere, and nothing from the query or the index is ever read as HTML
// or as a pattern:
//
// - the query is cut to a fixed length and split into plain words, matched with indexOf
//   (no RegExp is ever built from what a visitor types);
// - the index is checked piece by piece before use, and anything of the wrong shape is
//   dropped, so a damaged file gives fewer results or a message, never a broken page;
// - results are drawn as DOM nodes with textContent, and a link is only made for an
//   address this file recognises.
//
// This file has no imports and touches no globals, so scripts/test-history.mjs can run it
// in Node with a stand-in document.

export const LIMITS = Object.freeze({
  query: 200, // characters of the query that are read
  terms: 8, // words of it that are searched for
  term: 40, // characters of one word
  entries: 6000, // entries read from the index
  title: 300,
  text: 24000,
  code: 6000,
  results: 40,
  indexBytes: 8 * 1024 * 1024,
});

/** What each kind of entry is called on the page, in the order they're offered. */
export const KINDS = Object.freeze([
  ["decision", "Decisions"],
  ["spec", "Spec"],
  ["error", "Error codes"],
  ["example", "Examples"],
  ["phase", "Phase notes"],
  ["journal", "Journal"],
  ["history", "History"],
  ["guide", "Guides"],
]);
const KIND_NAMES = new Map(KINDS);

/** Lower case that never changes a text's length, so offsets found in the folded text
    are offsets in the original. */
export function fold(text) {
  const lower = text.toLowerCase();
  if (lower.length === text.length) return lower;
  let out = "";
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    out += c >= 65 && c <= 90 ? String.fromCharCode(c + 32) : text[i];
  }
  return out;
}

const isWordChar = (code) =>
  (code >= 48 && code <= 57) || (code >= 97 && code <= 122) || code === 95 || code > 127;

/** The query as the search reads it: a string, cut to length, folded, split into words.
    Anything that isn't a string is an empty query. */
export function normaliseQuery(raw) {
  if (typeof raw !== "string") return { text: "", terms: [] };
  const text = raw.slice(0, LIMITS.query);
  const folded = fold(text);
  const terms = [];
  let word = "";
  for (let i = 0; i <= folded.length && terms.length < LIMITS.terms; i++) {
    const code = i < folded.length ? folded.charCodeAt(i) : 32;
    if (isWordChar(code)) {
      if (word.length < LIMITS.term) word += folded[i];
    } else if (word) {
      if (!terms.includes(word)) terms.push(word);
      word = "";
    }
  }
  return { text, terms };
}

const str = (value, limit) => (typeof value === "string" ? value.slice(0, limit) : null);

/** A link the page is willing to make: a page of this site (a relative path with nothing
    that could leave it) or the project's own repository. Anything else is no link. */
export function safeUrl(url) {
  if (typeof url !== "string" || url.length > 500) return null;
  if (url.startsWith("https://github.com/sanjay-bhat/cairn/") || url.startsWith("https://cairnlang.ing/")) {
    return /^[\x21-\x7e]+$/.test(url) ? url : null;
  }
  // Relative: letters, digits and a few marks; no scheme, no `//`, no backslash.
  if (/^(\.\.?\/)*[A-Za-z0-9_\-./]*(#[A-Za-z0-9_\-.]*)?$/.test(url) && !url.includes("//")) return url;
  return null;
}

/** Checks what was read from search-index.json and keeps what is well formed.
    Returns `{ ok, entries, dropped, why }`; never throws. */
export function readIndex(value) {
  const bad = (why) => ({ ok: false, entries: [], dropped: 0, why });
  if (value === null || typeof value !== "object" || Array.isArray(value)) return bad("the index isn't an object");
  if (value.version !== 1) return bad("the index is a version this page doesn't read");
  if (!Array.isArray(value.entries)) return bad("the index has no list of entries");
  const entries = [];
  let dropped = 0;
  const count = Math.min(value.entries.length, LIMITS.entries);
  for (let i = 0; i < count; i++) {
    const e = value.entries[i];
    if (e === null || typeof e !== "object" || Array.isArray(e)) { dropped++; continue; }
    const kind = str(e.kind, 20), title = str(e.title, LIMITS.title), text = str(e.text, LIMITS.text);
    if (!kind || !KIND_NAMES.has(kind) || !title || text === null) { dropped++; continue; }
    const entry = {
      kind,
      title,
      text,
      section: str(e.section, LIMITS.title) ?? "",
      url: safeUrl(e.url),
      example: null,
      // Folded once, here, so a search is only indexOf.
      foldedTitle: fold(title),
      foldedText: fold(text),
      foldedSection: "",
      foldedCode: "",
    };
    entry.foldedSection = fold(entry.section);
    const x = e.example;
    if (x !== null && typeof x === "object" && !Array.isArray(x) && str(x.code, LIMITS.code)) {
      entry.example = {
        title: str(x.title, LIMITS.title) ?? "Example",
        code: str(x.code, LIMITS.code),
        output: str(x.output, LIMITS.code) ?? "",
        url: safeUrl(x.url),
      };
      entry.foldedCode = fold(entry.example.code + "\n" + entry.example.output);
    }
    entries.push(entry);
  }
  dropped += value.entries.length - count;
  if (!entries.length) return bad("the index has no entries this page can read");
  return { ok: true, entries, dropped, why: "" };
}

/** The same, from the file's text. A file that isn't JSON, or is far larger than the
    index could be, is refused. */
export function parseIndex(text) {
  if (typeof text !== "string") return readIndex(null);
  if (text.length > LIMITS.indexBytes) return { ok: false, entries: [], dropped: 0, why: "the index is larger than this page reads" };
  let value;
  try {
    value = JSON.parse(text);
  } catch {
    return { ok: false, entries: [], dropped: 0, why: "the index isn't valid JSON" };
  }
  return readIndex(value);
}

/** How many times `term` is in `text`, counted up to `most`. */
function count(text, term, most) {
  let n = 0, at = text.indexOf(term);
  while (at !== -1 && n < most) {
    n++;
    at = text.indexOf(term, at + term.length);
  }
  return n;
}

function startsWord(text, at) {
  return at === 0 || !isWordChar(text.charCodeAt(at - 1));
}

/** A stretch of `entry.text` around the first word found, cut into pieces marked as
    found or not, so the page can draw them without ever joining strings into HTML. */
function snippet(entry, terms) {
  const text = entry.text, folded = entry.foldedText;
  let first = -1;
  for (const t of terms) {
    const at = folded.indexOf(t);
    if (at !== -1 && (first === -1 || at < first)) first = at;
  }
  let start = Math.max(0, (first === -1 ? 0 : first) - 90);
  if (start > 0) {
    const space = text.indexOf(" ", start);
    if (space !== -1 && space < start + 40) start = space + 1;
  }
  let end = Math.min(text.length, start + 300);
  if (end < text.length) {
    const space = text.lastIndexOf(" ", end);
    if (space > start + 200) end = space;
  }
  // Which characters of the stretch are part of a found word.
  const marks = new Uint8Array(end - start);
  for (const t of terms) {
    let at = folded.indexOf(t, start), seen = 0;
    while (at !== -1 && at + t.length <= end && seen < 20) {
      marks.fill(1, at - start, at - start + t.length);
      seen++;
      at = folded.indexOf(t, at + t.length);
    }
  }
  const parts = [];
  for (let i = 0; i < marks.length; ) {
    let j = i;
    while (j < marks.length && marks[j] === marks[i]) j++;
    parts.push({ text: text.slice(start + i, start + j), hit: marks[i] === 1 });
    i = j;
  }
  return { before: start > 0, after: end < text.length, parts };
}

/**
 * Searches the entries `readIndex` returned. Every word of the query has to be found in
 * an entry (in its title, its section, its text or its example) for it to count.
 * `options.kind` keeps one kind of entry; `options.limit` is how many to return.
 * Returns `{ query, terms, total, results }`; never throws on any input.
 */
export function search(entries, raw, options = {}) {
  const { text, terms } = normaliseQuery(raw);
  const out = { query: text, terms, total: 0, results: [] };
  if (!terms.length || !Array.isArray(entries)) return out;
  const kind = typeof options.kind === "string" && KIND_NAMES.has(options.kind) ? options.kind : null;
  const limit = Math.max(1, Math.min(Number.isInteger(options.limit) ? options.limit : LIMITS.results, LIMITS.results));
  const found = [];
  for (let i = 0; i < entries.length; i++) {
    const e = entries[i];
    if (!e || typeof e.foldedText !== "string" || (kind && e.kind !== kind)) continue;
    let score = 0, all = true;
    for (const t of terms) {
      let s = 0;
      const inTitle = e.foldedTitle.indexOf(t);
      if (inTitle !== -1) s += startsWord(e.foldedTitle, inTitle) ? 30 : 16;
      // A title that opens with the word is the thing itself: "C0113: ...", "Decision 0016: ...".
      if (inTitle !== -1 && inTitle < 12 && startsWord(e.foldedTitle, inTitle)) s += 24;
      if (e.foldedSection.indexOf(t) !== -1) s += 8;
      const n = count(e.foldedText, t, 5);
      if (n) s += 4 + n;
      if (e.foldedCode && e.foldedCode.indexOf(t) !== -1) s += 3;
      if (!s) { all = false; break; }
      score += s;
    }
    if (!all) continue;
    // An entry with something to show for itself goes before one without.
    if (e.example) score += 2;
    found.push({ entry: e, score, order: i });
  }
  found.sort((a, b) => b.score - a.score || a.order - b.order);
  out.total = found.length;
  out.results = found.slice(0, limit).map((f) => ({ entry: f.entry, score: f.score, snippet: snippet(f.entry, terms) }));
  return out;
}

/**
 * Draws results into `list` (an element of `doc`), replacing what was there. Every piece
 * of text is set with textContent; nothing is parsed as HTML.
 */
export function renderResults(doc, list, found) {
  while (list.firstChild) list.removeChild(list.firstChild);
  const el = (tag, cls, text) => {
    const node = doc.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  };
  for (const { entry, snippet: snip } of found.results) {
    const item = el("li", "hit");
    const head = el("div", "hit-head");
    head.appendChild(el("span", "kind kind-" + entry.kind, KIND_NAMES.get(entry.kind)));
    let title;
    if (entry.url) {
      title = el("a", "hit-title", entry.title);
      title.setAttribute("href", entry.url);
    } else {
      title = el("span", "hit-title", entry.title);
    }
    head.appendChild(title);
    if (entry.section) head.appendChild(el("span", "hit-section", entry.section));
    item.appendChild(head);

    const p = el("p", "hit-text");
    if (snip.before) p.appendChild(doc.createTextNode("… "));
    for (const part of snip.parts) {
      p.appendChild(part.hit ? el("mark", "", part.text) : doc.createTextNode(part.text));
    }
    if (snip.after) p.appendChild(doc.createTextNode(" …"));
    item.appendChild(p);

    if (entry.example) {
      const box = el("details", "hit-example");
      box.appendChild(el("summary", "", "Example: " + entry.example.title));
      const pre = el("pre", "code");
      pre.appendChild(el("code", "", entry.example.code));
      box.appendChild(pre);
      if (entry.example.output) {
        box.appendChild(el("p", "hit-says", "What the compiler or the program says:"));
        const out = el("pre", "code out");
        out.appendChild(el("samp", "", entry.example.output));
        box.appendChild(out);
      }
      if (entry.example.url) {
        const more = el("a", "hit-more", "Open the file");
        more.setAttribute("href", entry.example.url);
        box.appendChild(more);
      }
      item.appendChild(box);
    }
    list.appendChild(item);
  }
}

/** The line under the search box: what was found, in words. */
export function summary(found, state) {
  if (state === "loading") return "Loading the index…";
  if (state === "broken") return "Search isn't available right now. The three histories below don't need it, and everything it searches is in the repository.";
  if (!found.terms.length) return found.query.trim() ? "Type a word or a code, such as C0231." : "";
  if (!found.total) return `Nothing found for “${found.query.trim()}”. Try one word, a decision's number (0016) or an error code (C0231).`;
  const shown = found.results.length;
  return shown < found.total ? `${found.total} results; the first ${shown} are shown.` : `${found.total} result${found.total === 1 ? "" : "s"}.`;
}
