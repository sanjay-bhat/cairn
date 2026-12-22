test("writes the index of the other Markdown files", async () => {
  const f = new FakeFiles([["docs/a.md", "one two three"], ["docs/index.md", "old index"], ["docs/notes.txt", "skip me"], ["docs/z/b.md", "four\nfive"]]);
  assertEqual(await writeIndex(f, "docs"), ok(2));
  assertEqual(f.texts.get("docs/index.md"), "- docs/a.md (3 words)\n- docs/z/b.md (2 words)");
  assertEqual(f.writes(), ["write docs/index.md"]);
});

test("a folder whose files can't be written", async () => {
  const f = new FakeFiles([["docs/a.md", "one two three"], ["docs/index.md", "old index"], ["docs/notes.txt", "skip me"], ["docs/z/b.md", "four\nfive"]]);
  f.readOnly = true;
  assertEqual(await writeIndex(f, "docs"), err({ kind: "denied", path: "docs/index.md" }));
});
