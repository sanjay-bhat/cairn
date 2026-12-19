test("titles in the ids' order, and the missing apart", async () => {
  const t = new FakeTracker([fakeIssue(1, "one", [], true), fakeIssue(2, "two", [], false), fakeIssue(3, "three", [], true)]);
  assertEqual(await titles(t, [3, 9, 1, 7, 2]), ok({ titles: ["three", "one", "two"], missing: [9, 7] }));
});

test("no ids", async () => {
  const t = new FakeTracker([fakeIssue(1, "one", [], true)]);
  assertEqual(await titles(t, []), ok({ titles: [], missing: [] }));
});

test("another error stops it", async () => {
  const t = new FakeTracker([fakeIssue(1, "one", [], true)]);
  t.down = true;
  const r = await titles(t, [1, 2]);
  assertTrue(!r.ok && r.error.kind === "refused");
});
