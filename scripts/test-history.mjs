// Tests the History pages' search against a built site, in Node:
//
//   node scripts/test-history.mjs target/site
//
// The search runs in the visitor's browser over an index made when the site is built. These
// tests hold it to what it promises: it finds things, and nothing a visitor types and
// nothing in a damaged index can break the page or become markup or a pattern. The page
// needs a browser; search.mjs is the part it is made of, and it is run here with a
// stand-in document that refuses every way of parsing text as HTML.

import { readFileSync, readdirSync, statSync } from "node:fs";
import { resolve, join } from "node:path";
import { pathToFileURL } from "node:url";
import assert from "node:assert/strict";

const site = resolve(process.argv[2] ?? "target/site");
const folder = resolve(site, "history");
const { LIMITS, KINDS, normaliseQuery, readIndex, parseIndex, search, renderResults, safeUrl, summary, fold } =
  await import(pathToFileURL(resolve(folder, "search.mjs")).href);

const indexText = readFileSync(resolve(folder, "search-index.json"), "utf8");
const index = parseIndex(indexText);

// ----------------------------------------------------------------- a stand-in document
// Records what is built. Setting innerHTML or outerHTML, or calling anything that parses
// HTML, throws: a search that reached for one would fail these tests.

class Node {
  constructor(tag) {
    this.tagName = tag;
    this.children = [];
    this.attributes = {};
    this.className = "";
    this._text = null;
  }
  set textContent(value) { this._text = String(value); this.children = []; }
  get textContent() { return this._text !== null ? this._text : this.children.map((c) => c.textContent).join(""); }
  set innerHTML(_) { throw new Error("innerHTML was set"); }
  set outerHTML(_) { throw new Error("outerHTML was set"); }
  insertAdjacentHTML() { throw new Error("insertAdjacentHTML was called"); }
  setAttribute(name, value) {
    if (name.startsWith("on") || name === "style" || name === "srcdoc") throw new Error(`the attribute ${name} was set`);
    this.attributes[name] = String(value);
  }
  appendChild(node) { this.children.push(node); return node; }
  removeChild(node) { this.children.splice(this.children.indexOf(node), 1); return node; }
  get firstChild() { return this.children[0] ?? null; }
  /** Every element under this one, itself included. */
  all() { return [this, ...this.children.flatMap((c) => (c instanceof Node ? c.all() : []))]; }
}
const doc = {
  createElement: (tag) => new Node(tag),
  createTextNode: (text) => ({ textContent: String(text) }),
  write() { throw new Error("document.write was called"); },
};
const ALLOWED_TAGS = new Set(["li", "div", "span", "a", "p", "mark", "details", "summary", "pre", "code", "samp"]);

function draw(found) {
  const list = new Node("ol");
  renderResults(doc, list, found);
  return list;
}

let passed = 0;
async function test(name, body) {
  try {
    await body();
    passed++;
  } catch (error) {
    console.error(`FAILED: ${name}\n${error.stack ?? error}`);
    process.exitCode = 1;
  }
}

// ---------------------------------------------------------------------- it finds things

await test("the built index is read whole, and has every kind of entry it should", () => {
  assert.equal(index.ok, true, index.why);
  assert.equal(index.dropped, 0);
  const kinds = new Set(index.entries.map((e) => e.kind));
  for (const kind of ["decision", "spec", "error", "example", "phase", "history", "guide"]) assert.ok(kinds.has(kind), kind);
  assert.ok(index.entries.length > 400);
  assert.ok(index.entries.length < LIMITS.entries, "the index has outgrown the page's limit");
  for (const e of index.entries) {
    assert.ok(e.url === null || safeUrl(e.url) === e.url);
    assert.ok(e.title.length < LIMITS.title && e.text.length < LIMITS.text, `${e.title} is longer than the page reads`);
  }
  // Every entry the build wrote has an address the page will link to.
  assert.equal(index.entries.filter((e) => e.url === null).length, 0);
});

await test("an error code finds its meaning and the program that produces it", () => {
  const found = search(index.entries, "C0113");
  assert.ok(found.total >= 1);
  const top = found.results[0].entry;
  assert.equal(top.kind, "error");
  assert.match(top.title, /^C0113/);
  assert.match(top.example.code, /null/);
  assert.match(top.example.output, /error\[C0113\]/);
  // Lower case, and with spaces around it, is the same question.
  assert.equal(search(index.entries, "  c0113 ").results[0].entry.title, top.title);
});

await test("every error code in docs/errors.md can be found, with an example", () => {
  const codes = new Set(index.entries.filter((e) => e.kind === "error").map((e) => e.title.slice(0, 5)));
  assert.ok(codes.size >= 50, `${codes.size} codes`);
  let withExample = 0;
  for (const code of codes) {
    const top = search(index.entries, code, { kind: "error" }).results[0];
    assert.ok(top && top.entry.title.startsWith(code), code);
    if (top.entry.example) withExample++;
  }
  // C0118 and C0399 have no corpus program (decision 0014); the rest do.
  assert.ok(withExample >= codes.size - 3, `${withExample} of ${codes.size} have an example`);
});

await test("a decision is found by its number, its subject and words from inside it", () => {
  assert.match(search(index.entries, "0016").results[0].entry.title, /^Decision 0016/);
  assert.match(search(index.entries, "typed holes").results[0].entry.title, /holes/i);
  const fuzz = search(index.entries, "fuzzer seed", { kind: "decision" });
  assert.ok(fuzz.results.some((r) => /0034/.test(r.entry.title)));
  // Every word has to be there: a word nothing has means no results.
  assert.equal(search(index.entries, "fuzzer zzzqqqxxx").total, 0);
});

await test("kinds narrow the search, and an unknown kind is ignored", () => {
  const all = search(index.entries, "permissions");
  const spec = search(index.entries, "permissions", { kind: "spec" });
  assert.ok(spec.total > 0 && spec.total < all.total);
  assert.ok(spec.results.every((r) => r.entry.kind === "spec"));
  assert.equal(search(index.entries, "permissions", { kind: "<img>" }).total, all.total);
  assert.equal(search(index.entries, "permissions", { kind: "constructor" }).total, all.total);
  assert.ok(search(index.entries, "permissions", { limit: 3 }).results.length <= 3);
  assert.ok(search(index.entries, "permissions", { limit: 1e9 }).results.length <= LIMITS.results);
});

await test("the found words are marked, and the pieces put back together are the text", () => {
  const found = search(index.entries, "sandbox");
  for (const r of found.results) {
    const joined = r.snippet.parts.map((p) => p.text).join("");
    assert.ok(r.entry.text.includes(joined));
    for (const p of r.snippet.parts) if (p.hit) assert.equal(fold(p.text), "sandbox");
  }
  assert.ok(found.results.some((r) => r.snippet.parts.some((p) => p.hit)));
});

// ------------------------------------------------------------- what a visitor can type

await test("the query is cut to length, and anything that isn't text is an empty query", () => {
  const long = "fuzzer ".repeat(100000);
  const q = normaliseQuery(long);
  assert.equal(q.text.length, LIMITS.query);
  assert.ok(q.terms.length <= LIMITS.terms);
  assert.ok(normaliseQuery("x".repeat(5000)).terms[0].length <= LIMITS.term);
  for (const odd of [undefined, null, 42, {}, [], ["a"], () => "a", Symbol("s"), { toString: () => "fuzzer" }]) {
    assert.deepEqual(normaliseQuery(odd), { text: "", terms: [] });
    assert.equal(search(index.entries, odd).total, 0);
  }
  for (const empty of ["", "   ", "\n\t", "!!! ??? ...", "\u0000", "<>&\"'"]) {
    assert.equal(search(index.entries, empty).total, 0);
    assert.equal(draw(search(index.entries, empty)).children.length, 0);
  }
});

await test("markup in the query stays text, wherever it ends up", () => {
  const attacks = [
    '<script>alert(1)</script>', '<img src=x onerror=alert(1)>', '"><svg onload=alert(1)>', "javascript:alert(1)",
    "</title><script>", "{{constructor.constructor('alert(1)')()}}", "${alert(1)}", "<mark>match</mark>", "&lt;b&gt;uses&amp;",
  ];
  for (const attack of attacks) {
    // With a word that does match, so results are drawn with the query in play.
    for (const typed of [attack, attack + " uses", "match " + attack]) {
      const found = search(index.entries, typed);
      const list = draw(found);
      for (const node of list.all().slice(1)) assert.ok(ALLOWED_TAGS.has(node.tagName), node.tagName);
      const said = summary(found, "");
      assert.equal(typeof said, "string");
      // The status line is set with textContent by the page; what it says is the query as typed.
      if (!found.total && found.terms.length) assert.ok(said.includes(found.query.trim()));
    }
  }
});

await test("a query that would be a ruinous pattern is only words", () => {
  const patterns = ["(a+)+$", "(.*)*x", "^(([a-z])+.)+[A-Z]([a-z])+$", "[[[[[[", "a{1,99999}{1,99999}", "\\", "(?<=a)+", ".*".repeat(60), "(".repeat(150)];
  const started = performance.now();
  for (const p of patterns) {
    const found = search(index.entries, p + " " + "a".repeat(40) + "!");
    assert.ok(Array.isArray(found.results));
    draw(found);
  }
  // Words are found with indexOf, so each of these is a pass over the index and no more.
  assert.ok(performance.now() - started < 3000, "searching took too long");
  // And a query is never a pattern: a dot matches a dot's neighbours as words, not any character.
  assert.equal(search(index.entries, "c.1.3").total, search(index.entries, "c 1 3").total);
});

await test("the heaviest query the limits allow is still quick", () => {
  // Eight one-letter words: each is in nearly every entry, the most counting there can be.
  const started = performance.now();
  for (let i = 0; i < 20; i++) draw(search(index.entries, "a e i o u s t n"));
  assert.ok((performance.now() - started) / 20 < 250, "a search takes more than a quarter of a second");
});

// ------------------------------------------------------------------- a damaged index

await test("an index that is missing, cut short or not an index is refused, not thrown", () => {
  const broken = [
    "", " ", "null", "42", '"text"', "[]", "{}", "{", indexText.slice(0, indexText.length / 2), "<!doctype html><title>404</title>",
    '{"version":1}', '{"version":2,"entries":[]}', '{"version":1,"entries":{}}', '{"version":1,"entries":[]}',
    '{"version":1,"entries":[null,1,"x",[],{}]}', '{"version":"1","entries":[{"kind":"spec","title":"a","text":"b"}]}',
  ];
  for (const text of broken) {
    const read = parseIndex(text);
    assert.equal(read.ok, false, text.slice(0, 40));
    assert.deepEqual(read.entries, []);
    assert.equal(typeof read.why, "string");
    assert.equal(search(read.entries, "fuzzer").total, 0);
  }
  for (const odd of [undefined, null, 7, {}, [], new Uint8Array(4)]) assert.equal(parseIndex(odd).ok, false);
  assert.equal(parseIndex("x".repeat(LIMITS.indexBytes + 1)).ok, false);
  assert.match(summary({ terms: [], query: "" }, "broken"), /isn't available/);
});

await test("entries of the wrong shape are dropped, and the rest still work", () => {
  const good = { kind: "spec", title: "A real entry", text: "about permissions", url: "expert/#a" };
  const read = readIndex({
    version: 1,
    entries: [
      good, null, 3, "x", [], {}, { kind: "spec" }, { kind: "spec", title: 5, text: "t" }, { kind: "nonsense", title: "t", text: "t" },
      { kind: "__proto__", title: "t", text: "t" }, { kind: "spec", title: "t", text: { length: 5 } }, { kind: "spec", title: "", text: "t" },
      { kind: "spec", title: "Odd extras", text: "permissions", url: 9, section: {}, example: "not an object" },
      { kind: "spec", title: "Half an example", text: "permissions", example: { title: 1, code: 2 } },
    ],
  });
  assert.equal(read.ok, true);
  assert.equal(read.entries.length, 3);
  assert.equal(read.dropped, 11);
  const found = search(read.entries, "permissions");
  assert.equal(found.total, 3);
  assert.ok(read.entries.every((e) => e.example === null));
  assert.equal(read.entries[1].url, null);
  draw(found);
});

await test("an index with markup, hostile links and odd keys draws as text with no link", () => {
  const hostile = JSON.parse(`{"version":1,"__proto__":{"polluted":true},"entries":[
    {"kind":"spec","title":"<img src=x onerror=alert(1)>","section":"<b>bold</b>","text":"needle <script>alert(1)</script> & more",
     "url":"javascript:alert(1)","__proto__":{"polluted":true},
     "example":{"title":"</summary><script>","code":"<script>alert(2)</script>","output":"<iframe>","url":"data:text/html,<script>alert(3)</script>"}},
    {"kind":"spec","title":"needle two","text":"needle","url":"//evil.example/x"},
    {"kind":"spec","title":"needle three","text":"needle","url":"https://evil.example/"},
    {"kind":"spec","title":"needle four","text":"needle","url":"https://github.com/sanjay-bhat/cairn/blob/main/x.md\\" onclick=\\"alert(1)"},
    {"kind":"spec","title":"needle five","text":"needle","url":"  JaVaScRiPt:alert(1)"},
    {"kind":"spec","title":"needle six","text":"needle","url":"expert/#a\\u0000b"},
    {"kind":"spec","title":"needle seven","text":"needle","url":"https://github.com/sanjay-bhat/cairn-evil/x"},
    {"kind":"spec","title":"needle eight","text":"needle","url":"vbscript:x"},
    {"kind":"spec","title":"needle nine","text":"needle","url":"\\\\\\\\evil.example\\\\x"},
    {"kind":"spec","title":"needle ok","text":"needle","url":"../roadmap/"}
  ]}`);
  const read = readIndex(hostile);
  assert.equal(read.ok, true);
  assert.equal({}.polluted, undefined);
  const found = search(read.entries, "needle");
  assert.equal(found.total, 10);
  const list = draw(found);
  const nodes = list.all().slice(1);
  for (const node of nodes) assert.ok(ALLOWED_TAGS.has(node.tagName), node.tagName);
  // The markup is there as characters, in text, and nowhere as an element or an attribute.
  assert.ok(list.textContent.includes("<img src=x onerror=alert(1)>"));
  assert.ok(list.textContent.includes("<script>alert(2)</script>"));
  const links = nodes.filter((n) => n.tagName === "a");
  assert.deepEqual(links.map((a) => a.attributes.href), ["../roadmap/"]);
  for (const node of nodes) assert.deepEqual(Object.keys(node.attributes).filter((k) => k !== "href"), []);
});

await test("only this site and the project's repository can be linked to", () => {
  for (const ok of ["expert/#0016-ai-first-tooling", "story/#p-1", "../roadmap/", "./newbie/", "expert.md",
    "https://github.com/sanjay-bhat/cairn/blob/main/docs/decisions/0001-focus.md#decision", "https://cairnlang.ing/history/"]) {
    assert.equal(safeUrl(ok), ok);
  }
  for (const bad of ["javascript:alert(1)", "JAVASCRIPT:alert(1)", " javascript:alert(1)", "data:text/html,x", "//evil.example", "http://github.com/sanjay-bhat/cairn/",
    "https://github.com/someone-else/cairn/", "https://github.com/sanjay-bhat/cairn/ x", "https://cairnlang.ing.evil.example/", "expert/?q=<script>", "a b",
    "\\\\server\\share", "mailto:x@example.com", "x".repeat(600), "", null, undefined, 5, {}, ["expert/"]]) {
    if (bad === "") continue; // an empty address is the page itself
    assert.equal(safeUrl(bad), null, String(bad));
  }
});

await test("more entries than the page reads are left out, not read", () => {
  const many = { version: 1, entries: Array.from({ length: LIMITS.entries + 500 }, (_, i) => ({ kind: "spec", title: `Entry ${i}`, text: "x".repeat(10) })) };
  const read = readIndex(many);
  assert.equal(read.entries.length, LIMITS.entries);
  assert.equal(read.dropped, 500);
  const big = readIndex({ version: 1, entries: [{ kind: "spec", title: "t".repeat(10000), text: "y".repeat(1e6) }] });
  assert.equal(big.entries[0].title.length, LIMITS.title);
  assert.equal(big.entries[0].text.length, LIMITS.text);
});

// --------------------------------------------------------------------------- the pages

const pages = ["index.html", "expert/index.html", "newbie/index.html", "story/index.html"].map((p) => [p, readFileSync(resolve(folder, p), "utf8")]);

await test("every History page has the strict policy, and nothing inline for it to refuse", () => {
  for (const [name, page] of pages) {
    const policy = page.match(/<meta http-equiv="Content-Security-Policy" content="([^"]*)">/)?.[1];
    assert.ok(policy, `${name} has no Content-Security-Policy`);
    const rules = Object.fromEntries(policy.split(";").map((r) => r.trim().split(/\s+/)).map(([k, ...v]) => [k, v]));
    assert.deepEqual(rules["default-src"], ["'none'"], name);
    assert.deepEqual(rules["script-src"], ["'self'"], name);
    assert.deepEqual(rules["connect-src"], ["'self'"], name);
    assert.deepEqual(rules["base-uri"], ["'none'"], name);
    assert.deepEqual(rules["form-action"], ["'none'"], name);
    assert.ok(!/unsafe-inline|unsafe-eval|\*|data:|blob:/.test(policy), `${name}: ${policy}`);
    // What the policy would refuse isn't there to be refused.
    // In any case, and an end tag with anything before its `>`, as a browser reads one
    // (`</script foo>` ends a script too).
    for (const script of page.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script\b[^>]*>/gi)) {
      assert.match(script[1], /\bsrc="/, `${name} has a script with code in it`);
      assert.equal(script[2].trim(), "", `${name} has a script with code in it`);
    }
    assert.ok(!/<style\b/i.test(page), `${name} has a <style> element`);
    assert.ok(!/\sstyle\s*=/i.test(page), `${name} has a style attribute`);
    assert.ok(!/\son[a-z]+\s*=\s*["']/i.test(page), `${name} has an inline event handler`);
    assert.ok(!/href\s*=\s*["']\s*javascript:/i.test(page), `${name} has a javascript: link`);
    assert.ok(!/\{\{\w+\}\}/.test(page), `${name} has a placeholder nothing filled`);
  }
});

await test("the pages' scripts never parse text as HTML or build a pattern from it", () => {
  for (const name of ["search.mjs", "page.mjs", "theme.js"]) {
    const code = readFileSync(resolve(folder, name), "utf8").replace(/\/\/.*$/gm, "").replace(/\/\*[\s\S]*?\*\//g, "");
    for (const banned of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "DOMParser", "createContextualFragment",
      "eval(", "new Function", "RegExp(", "setAttribute(\"on", "srcdoc", "import("]) {
      assert.ok(!code.includes(banned), `${name} uses ${banned}`);
    }
    // setTimeout and setInterval are only ever given a function.
    assert.ok(!/set(Timeout|Interval)\(\s*["'`]/.test(code), `${name} passes text to a timer`);
    // The one request the page makes is for the index beside it.
    assert.ok((code.match(/\bfetch\(/g) ?? []).length <= (name === "page.mjs" ? 1 : 0), `${name} makes a request it shouldn't`);
    assert.ok(!/https?:\/\//.test(code.replace(/"https:\/\/(github\.com\/sanjay-bhat\/cairn|cairnlang\.ing)\/"/g, "")), `${name} names another site`);
  }
  // The search box is cut to length by the page as well as by the search.
  assert.match(pages[0][1], /<input id="q"[^>]*maxlength="200"/);
  assert.equal(LIMITS.query, 200);
});

await test("the page works without a script: every history is a link, and the story is all there", () => {
  const hub = pages[0][1];
  for (const href of ["story/", "newbie/", "expert/", "expert.md", "newbie.md", "story.md", "search-index.json"]) {
    assert.ok(hub.includes(`href="${href}"`), `the hub doesn't link to ${href}`);
    const target = resolve(folder, href.endsWith("/") ? href + "index.html" : href);
    assert.ok(statSync(target).size > 0, href);
  }
  assert.match(hub, /<noscript>/);
  const story = pages[3][1];
  const panels = [...story.matchAll(/<article class="panel" id="([a-z0-9-]+)"/g)].map((m) => m[1]);
  assert.ok(panels.length >= 1);
  assert.equal(new Set(panels).size, panels.length);
  // Each panel names where it comes from, and its drawing has a description.
  const articles = story.split('<article class="panel"').slice(1);
  for (const a of articles) {
    assert.match(a, /From the record: <a href="https:\/\/github\.com\/sanjay-bhat\/cairn\//);
    assert.match(a, /<svg [^>]*role="img" aria-label="[^"]+"/);
  }
  // The story's text version has every panel.
  const text = readFileSync(resolve(folder, "story.md"), "utf8");
  assert.equal((text.match(/^### \d+\. /gm) ?? []).length, panels.length);
  // Motion is switched off for a visitor who asks, and only starts when a script is there.
  const css = readFileSync(resolve(folder, "history.css"), "utf8");
  assert.match(css, /@media \(prefers-reduced-motion: no-preference\)/);
  const outside = css.replace(/@media \(prefers-reduced-motion: no-preference\) \{[\s\S]*$/, "");
  assert.ok(!/\b(transition|animation)\s*:/.test(outside), "something moves outside the reduced-motion rule");
});

await test("the index is current: every decision record in the repository is in it, and the journal's newest entry", () => {
  // The index is made by the build and never kept in the repository, so it can only be
  // behind its sources if the build left something out. This looks.
  const titles = new Set(index.entries.filter((e) => e.kind === "decision").map((e) => e.title.slice(9, 13)));
  const records = readdirSync("docs/decisions").filter((n) => /^\d{4}-.+\.md$/.test(n));
  assert.ok(records.length >= 34);
  for (const name of records) assert.ok(titles.has(name.slice(0, 4)), `decision ${name} isn't in the search index`);
  let journal = null;
  try { journal = readFileSync("docs/history/journal.md", "utf8"); } catch { /* this branch has none yet */ }
  if (journal) {
    // As the index writes a title: the heading's text, without the backticks of its code.
    const last = [...journal.matchAll(/^## (.+)$/gm)].pop()[1].replace(/^[^:]*: /, "").replace(/`/g, "");
    assert.ok(index.entries.some((e) => e.kind === "journal" && e.title.includes(last)), `the journal entry "${last}" isn't in the search index`);
    assert.ok(readFileSync(resolve(folder, "journal/index.html"), "utf8").length > 0, "the journal has no page");
  }
});

await test("the page says what it was built from", () => {
  const hub = readFileSync(resolve(folder, "index.html"), "utf8");
  assert.match(hub, /<p class="stamp">Built [^<]+/);
  assert.match(hub, /Newest decision: <a href="[^"]+">\d{4}, /);
  const raw = JSON.parse(indexText);
  assert.equal(typeof raw.built, "string");
  assert.equal(typeof raw.commit, "string");
});

await test("nothing in the History folder is a kind of file the pages don't use", () => {
  const walk = (dir) => readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? walk(join(dir, n)) : [join(dir, n)]));
  for (const file of walk(folder)) assert.match(file, /\.(html|css|mjs|js|json|md)$/, file);
  assert.equal(KINDS.length, new Set(KINDS.map(([k]) => k)).size);
});

// -------------------------------------------------------------------- the guides and the spec

await test("every chapter of the spec is a page and Markdown, its links lead somewhere, and what isn't built says so", () => {
  const chapters = readdirSync("spec").filter((n) => /^\d\d-.+\.md$/.test(n)).map((n) => `spec/${n.slice(3, -3)}`);
  assert.ok(chapters.length >= 8);
  const others = ["spec", "docs", "language", "docs/built-in-types", "docs/errors", "docs/agents", "standard-library", "your-own-program", "database", "quick-start"];
  const llms = readFileSync(resolve(site, "llms.txt"), "utf8");
  for (const name of [...chapters, ...others]) {
    const file = resolve(site, name, "index.html");
    const page = readFileSync(file, "utf8");
    for (const [, href] of page.matchAll(/<a [^>]*href="([^"]+)"/g)) {
      if (/^[a-z]+:/.test(href)) continue;
      const [path, anchor] = href.split("#");
      const target = path === "" ? file : resolve(file, "..", path, path.endsWith("/") ? "index.html" : "");
      assert.ok(statSync(target, { throwIfNoEntry: false })?.isFile(), `/${name}/ links to ${href}, and the site has no such page`);
      if (anchor && target.endsWith(".html")) assert.ok(readFileSync(target, "utf8").includes(`id="${anchor}"`), `/${name}/ links to ${href}, and that page has no such heading`);
    }
    // The Markdown beside it: whole addresses, since it is read away from the site.
    const text = readFileSync(resolve(site, `${name}.md`), "utf8").replace(/^```.*?^```/gms, "").replace(/`[^`\n]+`/g, "");
    for (const [, link] of text.matchAll(/\]\(([^)\s]+)\)/g)) assert.match(link, /^https?:\/\//, `/${name}.md links to ${link}`);
    if (name !== "docs") assert.ok(llms.includes(`https://cairnlang.ing/${name}.md`), `llms.txt doesn't name /${name}.md`);
  }
  // A program that waits for something not built says so above itself, on the page and in the text.
  // Asked of every chapter, so that a marker worded another way can't lose it in silence.
  const says = /^<!-- unchecked: .*(?: comes | built yet).*-->$/gm;
  let marked = 0;
  for (const marker of readdirSync("spec").filter((n) => /^\d\d-.+\.md$/.test(n))) {
    const name = `spec/${marker.slice(3, -3)}`;
    const waiting = (readFileSync(join("spec", marker), "utf8").match(says) ?? []).length;
    marked += waiting;
    assert.equal((readFileSync(resolve(site, name, "index.html"), "utf8").match(/<strong>Not built yet:<\/strong>/g) ?? []).length, waiting, name);
    assert.equal((readFileSync(resolve(site, `${name}.md`), "utf8").match(/^\*\*Not built yet:\*\*/gm) ?? []).length, waiting, name);
  }
  assert.ok(marked > 0, "no program of the spec waits for anything: is a marker worded another way?");
  // The search leads to the site's own pages.
  const found = search(index.entries, "opaque", { kind: "spec" });
  assert.ok(found.total > 0 && found.results.every((r) => r.entry.url.startsWith("./../spec/")), "a search of the spec leaves the site");
});

// --------------------------------------------------------------------------- the whole site

await test("the site's headers contain a mistake, and no page asks another host for anything", async () => {
  const { createHash } = await import("node:crypto");
  const headers = readFileSync(resolve(site, "_headers"), "utf8");
  for (const name of ["Strict-Transport-Security", "X-Frame-Options: DENY", "X-Content-Type-Options: nosniff", "Permissions-Policy"]) {
    assert.ok(headers.includes(name), `_headers has no ${name}`);
  }
  const policy = headers.match(/Content-Security-Policy: (.*)/)?.[1];
  assert.ok(policy, "_headers has no Content-Security-Policy");
  const rules = Object.fromEntries(policy.split(";").map((r) => r.trim().split(/\s+/)).map(([k, ...v]) => [k, v]));
  assert.deepEqual(rules["default-src"], ["'none'"]);
  assert.deepEqual(rules["frame-ancestors"], ["'none'"]);
  assert.deepEqual(rules["base-uri"], ["'none'"]);
  assert.deepEqual(rules["connect-src"], ["'self'"]);
  assert.deepEqual(rules["font-src"], ["'self'"]);
  // Scripts: the site's own files, WebAssembly, and the inline scripts the build wrote.
  for (const source of rules["script-src"]) {
    assert.ok(source === "'self'" || source === "'wasm-unsafe-eval'" || /^'sha256-[A-Za-z0-9+/]{43}='$/.test(source), source);
  }
  const walk = (dir) => readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? walk(join(dir, n)) : [join(dir, n)]));
  let inline = 0;
  for (const file of walk(site).filter((f) => f.endsWith(".html"))) {
    const page = readFileSync(file, "utf8");
    assert.ok(!/fonts\.(googleapis|gstatic)\.com/.test(page), `${file} asks a font host`);
    assert.ok(!/<(script|link|img|iframe)[^>]+(src|href)="https?:\/\/(?!cairnlang\.ing)[^"]+"[^>]*(rel="stylesheet"|><\/script>)/.test(page), `${file} loads from another host`);
    // Every inline script that runs is one the policy names: anything else is refused.
    // Any case, and a closing tag with anything before its `>`: a browser reads those too.
    for (const [, attrs, body] of page.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script\b[^>]*>/gi)) {
      if (/src=|application\/(ld\+)?json/.test(attrs)) continue;
      inline++;
      const hash = `'sha256-${createHash("sha256").update(body, "utf8").digest("base64")}'`;
      assert.ok(rules["script-src"].includes(hash), `${file} has an inline script the policy would refuse`);
    }
  }
  assert.ok(inline >= 3, `${inline} inline scripts`);
  assert.ok(statSync(resolve(site, "fonts/fonts.css")).size > 1000);
  assert.ok(readFileSync(resolve(site, "fonts/OFL.txt"), "utf8").includes("SIL OPEN FONT LICENSE"));
});

console.log(`history: ${passed} tests passed${process.exitCode ? ", some failed" : ""}.`);
