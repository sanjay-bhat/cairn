test("saves the pages that could be fetched", async () => {
  const f = new FakeFiles([]);
  assertEqual(await savePages(new FakeWeb([["https://a.example", "page A"], ["https://c.example", "page C"]]), f, ["https://a.example", "https://b.example", "https://c.example"]), ok(["pages/1.md", "pages/3.md"]));
  assertEqual(f.texts.get("pages/3.md"), "page C");
  assertEqual(f.writes(), ["write pages/1.md", "write pages/3.md"]);
});

test("a write that fails stops it", async () => {
  const f = new FakeFiles([]);
  f.readOnly = true;
  assertEqual(await savePages(new FakeWeb([["https://a.example", "page A"], ["https://c.example", "page C"]]), f, ["https://b.example", "https://a.example"]), err({ kind: "denied", path: "pages/2.md" }));
});
