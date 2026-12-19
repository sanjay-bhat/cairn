test("every TODO line, in order", async () => {
  const f = new FakeFiles([["src/a.md", "line one\n  TODO: fix this  \nend"], ["src/b.bin", "x"], ["src/c.md", "TODO first\nno\nalso TODO later"]]);
  f.unreadable.push("src/b.bin");
  assertEqual(await findTodos(f, "src"), ok(["src/a.md:2: TODO: fix this", "src/c.md:1: TODO first", "src/c.md:3: also TODO later"]));
});

test("no TODOs", async () => {
  assertEqual(await findTodos(new FakeFiles([["src/a.md", "done"]]), "src"), ok([]));
});

test("a folder that isn't there", async () => {
  assertEqual(await findTodos(new FakeFiles([["src/a.md", "line one\n  TODO: fix this  \nend"], ["src/b.bin", "x"], ["src/c.md", "TODO first\nno\nalso TODO later"]]), "lib"), err({ kind: "missing", path: "lib" }));
});
