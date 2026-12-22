test("each page's title, in order", async () => {
  const w = new FakeWeb([["https://a.example", "intro\n# Getting started\n# Second"], ["https://b.example", "no title here"], ["https://c.example", "# Hello"]]);
  assertEqual(await pageTitles(w, ["https://c.example", "https://a.example", "https://gone.example", "https://b.example"]), ["Hello", "Getting started", "(unreachable)", "(untitled)"]);
});

test("no urls", async () => {
  const w = new FakeWeb([["https://a.example", "intro\n# Getting started\n# Second"], ["https://b.example", "no title here"], ["https://c.example", "# Hello"]]);
  assertEqual(await pageTitles(w, []), []);
  assertEqual(w.fetched, []);
});
