test("counts the words of the Markdown files", async () => {
  assertEqual(await wordCount(new FakeFiles([["docs/a.md", "Hello  world\nagain"], ["docs/b.txt", "not counted here"], ["docs/sub/c.md", "one"]]), "docs"), ok(4));
});

test("a folder that isn't there", async () => {
  assertEqual(await wordCount(new FakeFiles([["docs/a.md", "Hello  world\nagain"], ["docs/b.txt", "not counted here"], ["docs/sub/c.md", "one"]]), "nope"), err({ kind: "missing", path: "nope" }));
});

test("an unreadable file stops it", async () => {
  const f = new FakeFiles([["docs/a.md", "Hello  world\nagain"], ["docs/b.txt", "not counted here"], ["docs/sub/c.md", "one"]]);
  f.unreadable.push("docs/sub/c.md");
  assertEqual(await wordCount(f, "docs"), err({ kind: "unreadable", path: "docs/sub/c.md" }));
});
